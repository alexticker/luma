use std::mem::size_of;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_DEVICE_INFO_TYPE,
    DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
    DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SDR_WHITE_LEVEL,
    DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE_0,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DisplayConfigGetDeviceInfo,
    DisplayConfigSetDeviceInfo,
    GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS,
    QueryDisplayConfig,
};
use windows::Win32::Foundation::LUID;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HdrState {
    Unsupported,
    Supported,
    Active,
}

#[derive(Debug, Clone)]
pub struct DisplayTargetInfo {
    /// GDI display name, e.g. `\\.\DISPLAY1`
    pub gdi_name: String,
    /// EDID monitor friendly name, e.g. `P275MV`
    pub friendly_name: String,
    /// Full Win32 monitor device path
    #[allow(dead_code)]
    pub device_path: String,
    /// Stable monitor key parsed from hardware instance ID
    pub stable_key: String,
    /// EDID model identifier, e.g. `LHC275M`
    pub model_code: String,
    /// True if internal laptop panel (eDP / LVDS / Internal)
    pub is_internal: bool,
    pub adapter_id: LUID,
    pub target_id: u32,
    pub hdr_state: HdrState,
    /// Windows SDR content brightness in 0..=100 (80..=480 nits) when HDR is active/supported
    pub sdr_level_pct: Option<u32>,
}

/// Undocumented-but-standard Win32 DISPLAYCONFIG_DEVICE_INFO_SET_SDR_WHITE_LEVEL (-18)
/// Matches Windows Settings -> System -> Display -> HDR -> SDR content brightness slider.
const DISPLAYCONFIG_DEVICE_INFO_SET_SDR_WHITE_LEVEL: i32 = -18;
/// Win11 24H2+ `DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE` (16): toggles HDR independently of ACM.
const DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE: i32 = 16;

#[repr(C)]
struct DisplayConfigSetSdrWhiteLevel {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    sdr_white_level: u32,
    final_value: u8,
}

#[repr(C)]
struct DisplayConfigSetHdrState {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
}

fn wide_slice_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}

fn parse_device_path_parts(path: &str, fallback_gdi: &str) -> (String, String) {
    // Typical path: `\\?\DISPLAY#LHC275M#5&12345678&0&UID4356#{e6f07b5f-...}`
    let parts: Vec<&str> = path.split('#').collect();
    if parts.len() >= 3 {
        let model = parts[1].to_uppercase();
        let instance = parts[2].split('_').next().unwrap_or(parts[2]).to_string();
        return (instance, model);
    }
    (fallback_gdi.to_string(), String::new())
}

pub fn query_active_displays() -> Vec<DisplayTargetInfo> {
    let mut results = Vec::new();

    unsafe {
        let mut num_paths: u32 = 0;
        let mut num_modes: u32 = 0;
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut num_paths, &mut num_modes)
            .is_err()
        {
            return results;
        }
        if num_paths == 0 {
            return results;
        }

        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); num_paths as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); num_modes as usize];

        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut num_paths,
            paths.as_mut_ptr(),
            &mut num_modes,
            modes.as_mut_ptr(),
            None,
        )
        .is_err()
        {
            return results;
        }
        paths.truncate(num_paths as usize);

        for path in &paths {
            let adapter_id = path.targetInfo.adapterId;
            let target_id = path.targetInfo.id;
            let source_id = path.sourceInfo.id;

            // Source GDI name (e.g. \\.\DISPLAY1)
            let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: source_id,
                },
                ..Default::default()
            };
            let gdi_name = if DisplayConfigGetDeviceInfo(&mut src_name.header) == 0 {
                wide_slice_to_string(&src_name.viewGdiDeviceName)
            } else {
                String::new()
            };

            // Target EDID friendly name + device path
            let mut tgt_name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: adapter_id,
                    id: target_id,
                },
                ..Default::default()
            };
            let (friendly_name, device_path) =
                if DisplayConfigGetDeviceInfo(&mut tgt_name.header) == 0 {
                    (
                        wide_slice_to_string(&tgt_name.monitorFriendlyDeviceName),
                        wide_slice_to_string(&tgt_name.monitorDevicePath),
                    )
                } else {
                    (String::new(), String::new())
                };

            let (stable_key, model_code) = parse_device_path_parts(&device_path, &gdi_name);

            let tech = path.targetInfo.outputTechnology;
            let is_internal = tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
                || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
                || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS
                || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED;

            // HDR Advanced Color status
            let hdr_state = query_hdr_state(adapter_id, target_id);
            let sdr_level_pct = query_sdr_white_level(adapter_id, target_id);

            results.push(DisplayTargetInfo {
                gdi_name,
                friendly_name,
                device_path,
                stable_key,
                model_code,
                is_internal,
                adapter_id,
                target_id,
                hdr_state,
                sdr_level_pct,
            });
        }
    }

    results
}

pub fn query_hdr_state(adapter_id: LUID, target_id: u32) -> HdrState {
    unsafe {
        let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                size: size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32,
                adapterId: adapter_id,
                id: target_id,
            },
            ..Default::default()
        };
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return HdrState::Unsupported;
        }
        let bits = info.Anonymous.value;
        let supported = (bits & 0x1) != 0;
        let enabled = (bits & 0x2) != 0;
        if enabled {
            HdrState::Active
        } else if supported {
            HdrState::Supported
        } else {
            HdrState::Unsupported
        }
    }
}

/// Reads Windows SDR content white level as 0..=100% (maps 80..=480 nits, raw 1000..=6000)
pub fn query_sdr_white_level(adapter_id: LUID, target_id: u32) -> Option<u32> {
    unsafe {
        let mut info = DISPLAYCONFIG_SDR_WHITE_LEVEL {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                adapterId: adapter_id,
                id: target_id,
            },
            ..Default::default()
        };
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return None;
        }
        // Raw value 1000 = 80 nits (0%), 6000 = 480 nits (100%), step = 50 per 1%
        let raw = info.SDRWhiteLevel;
        if raw < 1000 {
            return Some(0);
        }
        let pct = ((raw - 1000) + 25) / 50;
        Some(pct.min(100))
    }
}

/// Sets Windows SDR content brightness (0..=100%) on an HDR display.
pub fn set_sdr_white_level(adapter_id: LUID, target_id: u32, percent: u32) -> bool {
    let pct = percent.min(100);
    let raw = 1000 + pct * 50;
    unsafe {
        let req = DisplayConfigSetSdrWhiteLevel {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(DISPLAYCONFIG_DEVICE_INFO_SET_SDR_WHITE_LEVEL),
                size: size_of::<DisplayConfigSetSdrWhiteLevel>() as u32,
                adapterId: adapter_id,
                id: target_id,
            },
            sdr_white_level: raw,
            final_value: 1,
        };
        DisplayConfigSetDeviceInfo(&req.header) == 0
    }
}

/// Toggles Windows HDR on or off for a specific display target.
/// Prefers Win11 24H2+ `DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE` (16) and falls back to
/// `DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE` (10) on earlier Windows 10/11 builds.
pub fn set_hdr_enabled(adapter_id: LUID, target_id: u32, enable: bool) -> bool {
    let bit = u32::from(enable);
    unsafe {
        let hdr_req = DisplayConfigSetHdrState {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE),
                size: size_of::<DisplayConfigSetHdrState>() as u32,
                adapterId: adapter_id,
                id: target_id,
            },
            value: bit,
        };
        if DisplayConfigSetDeviceInfo(&hdr_req.header) == 0 {
            return true;
        }
        let adv_req = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
                size: size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32,
                adapterId: adapter_id,
                id: target_id,
            },
            Anonymous: DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE_0 { value: bit },
        };
        DisplayConfigSetDeviceInfo(&adv_req.header) == 0
    }
}

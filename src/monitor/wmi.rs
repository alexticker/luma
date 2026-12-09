use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOLE_AUTHENTICATION_CAPABILITIES,
    RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{
    VARIANT, VT_BSTR, VT_I2, VT_I4, VT_UI1, VT_UI2, VT_UI4, VariantClear,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE, WbemLocator,
};
use windows_core::{BSTR, PCWSTR, w};

#[derive(Debug, Clone)]
pub struct WmiBrightnessInfo {
    pub instance_name: String,
    pub brightness: u32,
}

fn connect_root_wmi() -> windows_core::Result<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let services = locator.ConnectServer(
            &BSTR::from("ROOT\\WMI"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )?;
        let _ = CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOLE_AUTHENTICATION_CAPABILITIES(0),
        );
        Ok(services)
    }
}

fn variant_to_string(v: &VARIANT) -> Option<String> {
    unsafe {
        if v.Anonymous.Anonymous.vt == VT_BSTR {
            let bstr: &BSTR = &v.Anonymous.Anonymous.Anonymous.bstrVal;
            Some(String::from_utf16_lossy(bstr))
        } else {
            None
        }
    }
}

fn variant_to_u32(v: &VARIANT) -> Option<u32> {
    unsafe {
        let vt = v.Anonymous.Anonymous.vt;
        if vt == VT_UI1 {
            Some(v.Anonymous.Anonymous.Anonymous.bVal as u32)
        } else if vt == VT_UI2 {
            Some(v.Anonymous.Anonymous.Anonymous.uiVal as u32)
        } else if vt == VT_UI4 {
            Some(v.Anonymous.Anonymous.Anonymous.ulVal)
        } else if vt == VT_I2 {
            Some(v.Anonymous.Anonymous.Anonymous.iVal.max(0) as u32)
        } else if vt == VT_I4 {
            Some(v.Anonymous.Anonymous.Anonymous.lVal.max(0) as u32)
        } else {
            None
        }
    }
}

/// Reads laptop internal panel brightness via native COM WMI (zero external process spawning).
pub fn get_internal_brightness() -> Option<WmiBrightnessInfo> {
    let services = connect_root_wmi().ok()?;
    unsafe {
        let enumerator = services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT InstanceName, CurrentBrightness FROM WmiMonitorBrightness"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;

        let mut objects: [Option<IWbemClassObject>; 1] = [None];
        let mut returned: u32 = 0;
        let _ = enumerator.Next(WBEM_INFINITE, &mut objects, &mut returned);
        if returned == 0 {
            return None;
        }
        let obj = objects[0].as_ref()?;

        let mut v_name = VARIANT::default();
        let mut v_cur = VARIANT::default();
        let ok1 = obj.Get(w!("InstanceName"), 0, &mut v_name, None, None).is_ok();
        let ok2 = obj
            .Get(w!("CurrentBrightness"), 0, &mut v_cur, None, None)
            .is_ok();

        let instance_name = if ok1 { variant_to_string(&v_name) } else { None };
        let brightness = if ok2 { variant_to_u32(&v_cur) } else { None };

        let _ = VariantClear(&mut v_name);
        let _ = VariantClear(&mut v_cur);

        Some(WmiBrightnessInfo {
            instance_name: instance_name?,
            brightness: brightness.unwrap_or(50).min(100),
        })
    }
}

/// Sets laptop internal panel brightness (0..=100) via native COM WMI `WmiSetBrightness`.
pub fn set_internal_brightness(instance_name: &str, brightness: u32) -> bool {
    let level = brightness.min(100) as u8;
    let Ok(services) = connect_root_wmi() else {
        return false;
    };
    unsafe {
        let mut class_obj: Option<IWbemClassObject> = None;
        if services
            .GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                Default::default(),
                None,
                Some(&mut class_obj),
                None,
            )
            .is_err()
        {
            return false;
        }
        let Some(class_obj) = class_obj else {
            return false;
        };

        let mut in_params_def: Option<IWbemClassObject> = None;
        if class_obj
            .GetMethod(
                w!("WmiSetBrightness"),
                0,
                &mut in_params_def,
                std::ptr::null_mut(),
            )
            .is_err()
        {
            return false;
        }
        let Some(in_params_def) = in_params_def else {
            return false;
        };
        let Ok(in_params) = in_params_def.SpawnInstance(0) else {
            return false;
        };

        let mut v_timeout = VARIANT::default();
        (*v_timeout.Anonymous.Anonymous).vt = VT_UI4;
        (*v_timeout.Anonymous.Anonymous).Anonymous.ulVal = 0;

        let mut v_level = VARIANT::default();
        (*v_level.Anonymous.Anonymous).vt = VT_UI1;
        (*v_level.Anonymous.Anonymous).Anonymous.bVal = level;

        let put_ok = in_params.Put(w!("Timeout"), 0, &v_timeout, 0).is_ok()
            && in_params.Put(w!("Brightness"), 0, &v_level, 0).is_ok();
        if !put_ok {
            return false;
        }

        let escaped = instance_name.replace('\\', "\\\\").replace('\'', "\\'");
        let obj_path = format!("WmiMonitorBrightnessMethods.InstanceName='{}'", escaped);
        services
            .ExecMethod(
                &BSTR::from(obj_path),
                &BSTR::from("WmiSetBrightness"),
                Default::default(),
                None,
                &in_params,
                None,
                None,
            )
            .is_ok()
    }
}

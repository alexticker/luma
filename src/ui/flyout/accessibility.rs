use super::*;
use crate::i18n::{Locale, strings};
use crate::monitor::ddcci::COMMON_INPUTS;
use crate::uia::{self, Kind, Node, Request};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_SHIFT};

fn info(st: &FlyoutState, r: &HitRegion) -> Option<(String, String, Kind)> {
    use HitRegion::*;
    use Kind::*;
    let s = strings(st.language);
    let zh = s.locale == Locale::ZhCn;
    let (name, kind) = match *r {
        FooterLink => (s.link_sliders, Toggle(st.linked)),
        FooterSettings => (s.menu_settings, Button),
        FooterSleep => (s.menu_turn_off, Button),
        FooterRefresh => (s.menu_refresh, Button),
        BrightnessSlider(i) | ContrastSlider(i) | HdrBadge(i) | InputPill(i, _) => {
            let m = st.monitors.get(i)?;
            let (label, kind) = match *r {
                BrightnessSlider(_) => (
                    if zh { "亮度" } else { "Brightness" },
                    Slider(0, 100, m.brightness as i32),
                ),
                ContrastSlider(_) => (
                    if zh { "对比度" } else { "Contrast" },
                    Slider(0, 100, m.contrast? as i32),
                ),
                InputPill(_, code) => (
                    COMMON_INPUTS.iter().find(|(v, _)| *v == code)?.1,
                    Choice(m.input_source == Some(code)),
                ),
                _ => (s.sdr_when_hdr, Toggle(m.using_sdr)),
            };
            return Some((
                format!("{r:?}-{}", m.key),
                format!("{} {label}", m.display_name),
                kind,
            ));
        }
    };
    Some((format!("{r:?}"), name.to_string(), kind))
}
pub(super) fn publish(hwnd: HWND, dpi: u32, st: &FlyoutState) {
    uia::publish(hwnd, dpi, || {
        st.hit_boxes
            .iter()
            .map(|h| {
                let (id, label, kind) = info(st, &h.region)
                    .unwrap_or_else(|| (String::new(), String::new(), Kind::Button));
                Node::new(
                    id,
                    label,
                    kind,
                    h.rect,
                    0.,
                    st.focus.as_ref() == Some(&h.region),
                )
            })
            .collect()
    })
}
pub(super) fn dispatch(hwnd: HWND, st: &mut FlyoutState) {
    if !st.visible || st.anim_mode == AnimMode::Closing {
        let _ = uia::take(hwnd);
        return;
    }
    let Some((i, key, req)) = uia::take(hwnd) else {
        return;
    };
    let Some(hit) = st.hit_boxes.get(i) else {
        return;
    };
    if info(st, &hit.region).is_none_or(|v| v.0 != key) {
        return;
    }
    let r = hit.region.clone();
    match req {
        Request::Focus => {
            st.focus = Some(r);
            unsafe {
                let _ = SetFocus(Some(hwnd));
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        Request::Set(v) => match r {
            HitRegion::BrightnessSlider(idx) => set_level(hwnd, st, idx, false, v as u32),
            HitRegion::ContrastSlider(idx) => set_level(hwnd, st, idx, true, v as u32),
            _ => {}
        },
        Request::Activate => activate(hwnd, st, r),
        Request::Scroll => {}
    }
}
pub(super) fn keyboard(hwnd: HWND, st: &mut FlyoutState, key: usize) -> bool {
    let n = st.hit_boxes.len();
    if n == 0 {
        return false;
    }
    let active = st
        .hit_boxes
        .iter()
        .position(|hit| Some(&hit.region) == st.focus.as_ref());
    if key == 9 {
        let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let index = if back {
            (active.unwrap_or(0) + n - 1) % n
        } else {
            active.map_or(0, |i| (i + 1) % n)
        };
        st.focus = Some(st.hit_boxes[index].region.clone());
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        return true;
    }
    let Some(idx) = active else { return false };
    let r = st.hit_boxes[idx].region.clone();
    if matches!(key, 13 | 32) {
        activate(hwnd, st, r);
        return true;
    }
    if let HitRegion::BrightnessSlider(i) | HitRegion::ContrastSlider(i) = r
        && let Some((_, _, Kind::Slider(_, _, value))) = info(st, &r)
    {
        let v = match key {
            37 | 40 => value - 1,
            38 | 39 => value + 1,
            36 => 0,
            35 => 100,
            _ => return false,
        };
        set_level(
            hwnd,
            st,
            i,
            matches!(r, HitRegion::ContrastSlider(_)),
            v.clamp(0, 100) as u32,
        );
        return true;
    }
    false
}

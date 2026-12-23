//! Zero-dependency SVG path (`M/m/L/l/H/h/V/v/C/c/S/s/Q/q/A/a/Z/z`) to Direct2D
//! `ID2D1PathGeometry` builder for caller-supplied custom SVG icons.

use crate::SvgFillRule;
use windows::Win32::Graphics::Direct2D::{
    Common::{
        D2D_SIZE_F, D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
        D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING,
    },
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_QUADRATIC_BEZIER_SEGMENT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1Factory,
    ID2D1PathGeometry,
};
use windows_core::Result;
use windows_numerics::Vector2;

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws_comma(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_whitespace() || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek_cmd(&mut self) -> Option<u8> {
        self.skip_ws_comma();
        let &b = self.bytes.get(self.pos)?;
        b.is_ascii_alphabetic().then_some(b)
    }

    fn has_number(&mut self) -> bool {
        self.skip_ws_comma();
        matches!(
            self.bytes.get(self.pos),
            Some(b'0'..=b'9' | b'-' | b'+' | b'.')
        )
    }

    fn next_f32(&mut self) -> Option<f32> {
        self.skip_ws_comma();
        let start = self.pos;
        if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        let mut seen_dot = false;
        while let Some(&b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else if b == b'.' && !seen_dot {
                seen_dot = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_ws_comma();
        match self.bytes.get(self.pos) {
            Some(b'0') => {
                self.pos += 1;
                Some(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }
}

pub(crate) fn build_geometry(
    factory: &ID2D1Factory,
    d: &str,
    fill_rule: SvgFillRule,
) -> Result<ID2D1PathGeometry> {
    let geom = unsafe { factory.CreatePathGeometry()? };
    let sink = unsafe { geom.Open()? };
    let mode = match fill_rule {
        SvgFillRule::Winding => D2D1_FILL_MODE_WINDING,
        SvgFillRule::EvenOdd => D2D1_FILL_MODE_ALTERNATE,
    };
    unsafe { sink.SetFillMode(mode) };

    let mut p = Parser::new(d);
    let mut cmd = 0u8;
    let mut prev_cmd = 0u8;
    let mut cur = (0.0f32, 0.0f32);
    let mut start = (0.0f32, 0.0f32);
    let mut last_ctrl = (0.0f32, 0.0f32);
    let mut in_figure = false;

    let ensure_figure = |cur: (f32, f32), start: &mut (f32, f32), in_figure: &mut bool| {
        if !*in_figure {
            *start = cur;
            unsafe {
                sink.BeginFigure(Vector2 { X: cur.0, Y: cur.1 }, D2D1_FIGURE_BEGIN_FILLED);
            }
            *in_figure = true;
        }
    };

    loop {
        if let Some(c) = p.peek_cmd() {
            cmd = c;
            p.pos += 1;
        } else if cmd == 0 || !p.has_number() {
            break;
        }

        match cmd {
            b'M' | b'm' => {
                let (Some(x), Some(y)) = (p.next_f32(), p.next_f32()) else {
                    break;
                };
                if in_figure {
                    unsafe { sink.EndFigure(D2D1_FIGURE_END_OPEN) };
                }
                let pt = if cmd == b'm' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                cur = pt;
                start = pt;
                last_ctrl = pt;
                unsafe {
                    sink.BeginFigure(Vector2 { X: pt.0, Y: pt.1 }, D2D1_FIGURE_BEGIN_FILLED);
                }
                in_figure = true;
                prev_cmd = cmd;
                cmd = if cmd == b'm' { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let (Some(x), Some(y)) = (p.next_f32(), p.next_f32()) else {
                    break;
                };
                ensure_figure(cur, &mut start, &mut in_figure);
                cur = if cmd == b'l' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                last_ctrl = cur;
                prev_cmd = cmd;
                unsafe { sink.AddLine(Vector2 { X: cur.0, Y: cur.1 }) };
            }
            b'H' | b'h' => {
                let Some(x) = p.next_f32() else { break };
                ensure_figure(cur, &mut start, &mut in_figure);
                cur.0 = if cmd == b'h' { cur.0 + x } else { x };
                last_ctrl = cur;
                prev_cmd = cmd;
                unsafe { sink.AddLine(Vector2 { X: cur.0, Y: cur.1 }) };
            }
            b'V' | b'v' => {
                let Some(y) = p.next_f32() else { break };
                ensure_figure(cur, &mut start, &mut in_figure);
                cur.1 = if cmd == b'v' { cur.1 + y } else { y };
                last_ctrl = cur;
                prev_cmd = cmd;
                unsafe { sink.AddLine(Vector2 { X: cur.0, Y: cur.1 }) };
            }
            b'C' | b'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    p.next_f32(),
                    p.next_f32(),
                    p.next_f32(),
                    p.next_f32(),
                    p.next_f32(),
                    p.next_f32(),
                ) else {
                    break;
                };
                ensure_figure(cur, &mut start, &mut in_figure);
                let (p1, p2, p3) = if cmd == b'c' {
                    (
                        (cur.0 + x1, cur.1 + y1),
                        (cur.0 + x2, cur.1 + y2),
                        (cur.0 + x, cur.1 + y),
                    )
                } else {
                    ((x1, y1), (x2, y2), (x, y))
                };
                cur = p3;
                last_ctrl = p2;
                prev_cmd = cmd;
                unsafe {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: Vector2 { X: p1.0, Y: p1.1 },
                        point2: Vector2 { X: p2.0, Y: p2.1 },
                        point3: Vector2 { X: p3.0, Y: p3.1 },
                    });
                }
            }
            b'S' | b's' => {
                let (Some(x2), Some(y2), Some(x), Some(y)) =
                    (p.next_f32(), p.next_f32(), p.next_f32(), p.next_f32())
                else {
                    break;
                };
                ensure_figure(cur, &mut start, &mut in_figure);
                let p1 = if matches!(prev_cmd, b'C' | b'c' | b'S' | b's') {
                    (2.0 * cur.0 - last_ctrl.0, 2.0 * cur.1 - last_ctrl.1)
                } else {
                    cur
                };
                let (p2, p3) = if cmd == b's' {
                    ((cur.0 + x2, cur.1 + y2), (cur.0 + x, cur.1 + y))
                } else {
                    ((x2, y2), (x, y))
                };
                cur = p3;
                last_ctrl = p2;
                prev_cmd = cmd;
                unsafe {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: Vector2 { X: p1.0, Y: p1.1 },
                        point2: Vector2 { X: p2.0, Y: p2.1 },
                        point3: Vector2 { X: p3.0, Y: p3.1 },
                    });
                }
            }
            b'Q' | b'q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) =
                    (p.next_f32(), p.next_f32(), p.next_f32(), p.next_f32())
                else {
                    break;
                };
                ensure_figure(cur, &mut start, &mut in_figure);
                let (p1, p2) = if cmd == b'q' {
                    ((cur.0 + x1, cur.1 + y1), (cur.0 + x, cur.1 + y))
                } else {
                    ((x1, y1), (x, y))
                };
                cur = p2;
                last_ctrl = p1;
                prev_cmd = cmd;
                unsafe {
                    sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                        point1: Vector2 { X: p1.0, Y: p1.1 },
                        point2: Vector2 { X: p2.0, Y: p2.1 },
                    });
                }
            }
            b'T' | b't' => {
                let (Some(x), Some(y)) = (p.next_f32(), p.next_f32()) else {
                    break;
                };
                ensure_figure(cur, &mut start, &mut in_figure);
                let p1 = if matches!(prev_cmd, b'Q' | b'q' | b'T' | b't') {
                    (2.0 * cur.0 - last_ctrl.0, 2.0 * cur.1 - last_ctrl.1)
                } else {
                    cur
                };
                let p2 = if cmd == b't' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                cur = p2;
                last_ctrl = p1;
                prev_cmd = cmd;
                unsafe {
                    sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                        point1: Vector2 { X: p1.0, Y: p1.1 },
                        point2: Vector2 { X: p2.0, Y: p2.1 },
                    });
                }
            }
            b'A' | b'a' => {
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                    p.next_f32(),
                    p.next_f32(),
                    p.next_f32(),
                    p.next_flag(),
                    p.next_flag(),
                    p.next_f32(),
                    p.next_f32(),
                ) else {
                    break;
                };
                let prev = cur;
                cur = if cmd == b'a' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                last_ctrl = cur;
                prev_cmd = cmd;
                if (cur.0 - prev.0).abs() <= f32::EPSILON && (cur.1 - prev.1).abs() <= f32::EPSILON
                {
                    continue;
                }
                ensure_figure(prev, &mut start, &mut in_figure);
                let (arx, ary) = (rx.abs(), ry.abs());
                if arx <= f32::EPSILON || ary <= f32::EPSILON {
                    unsafe { sink.AddLine(Vector2 { X: cur.0, Y: cur.1 }) };
                } else {
                    unsafe {
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: Vector2 { X: cur.0, Y: cur.1 },
                            size: D2D_SIZE_F {
                                width: arx,
                                height: ary,
                            },
                            rotationAngle: rot,
                            sweepDirection: if sweep {
                                D2D1_SWEEP_DIRECTION_CLOCKWISE
                            } else {
                                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                            },
                            arcSize: if large {
                                D2D1_ARC_SIZE_LARGE
                            } else {
                                D2D1_ARC_SIZE_SMALL
                            },
                        });
                    }
                }
            }
            b'Z' | b'z' => {
                if in_figure {
                    unsafe { sink.EndFigure(D2D1_FIGURE_END_CLOSED) };
                    in_figure = false;
                }
                cur = start;
                last_ctrl = start;
                prev_cmd = cmd;
                cmd = 0;
            }
            _ => break,
        }
    }

    if in_figure {
        unsafe { sink.EndFigure(D2D1_FIGURE_END_OPEN) };
    }
    unsafe { sink.Close()? };
    Ok(geom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory,
    };

    #[test]
    fn builds_valid_d2d_geometries_for_custom_svg_paths() {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .expect("D2D1 factory");
        let samples = [
            "M12.5 6a4 4 0 0 1 0 8H11a.5.5 0 0 1 0-1h1.5a3 3 0 1 0 0-6H11a.5.5 0 0 1 0-1h1.5ZM7.5 6H9a.5.5 0 0 1 0 1H7.5a3 3 0 0 0 0 6H9a.5.5 0 0 1 0 1H7.5a4 4 0 0 1 0-8Zm-.5 3.5h6a.5.5 0 0 1 0 1H7a.5.5 0 0 1 0-1Z",
            "M10.17 2.01a.5.5 0 0 1 .33.66A6.5 6.5 0 0 0 16.84 11a.5.5 0 0 1 .48.65A7.5 7.5 0 1 1 9.5 2.02a.5.5 0 0 1 .67-.01ZM9.36 3.05a6.5 6.5 0 1 0 6.6 8.85A7.5 7.5 0 0 1 9.36 3.05Z",
            "M2 10Q10 2 18 10T34 10Z",
            "M2 10C4 2 8 2 10 10S16 18 18 10Z",
        ];
        for path in samples {
            let geom =
                build_geometry(&factory, path, SvgFillRule::Winding).expect("valid geometry");
            let bounds = unsafe { geom.GetBounds(None) }.expect("bounds");
            assert!(bounds.right > bounds.left, "{bounds:?}");
        }
        // Even-odd hollow concentric square path must build cleanly with D2D1_FILL_MODE_ALTERNATE.
        let donut = build_geometry(&factory, "M2 2H22V22H2ZM6 6H18V18H6Z", SvgFillRule::EvenOdd)
            .expect("even-odd geometry");
        let b = unsafe { donut.GetBounds(None) }.expect("bounds");
        assert!((b.right - b.left - 20.0).abs() < 0.01);
    }

    #[test]
    fn handles_post_z_commands_zero_radius_arcs_and_overflow_floats() {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .expect("D2D1 factory");
        let edge_cases = [
            // Non-M drawing command immediately after Z (SVG 1.1 allows continuing from subpath start).
            "M0 0L10 0L10 10ZL20 20L0 20Z",
            // Path starting with L without an explicit leading M.
            "L10 10H20V0Z",
            // Zero-radius arc (straight line per SVG spec) + coincident-endpoint arc (no-op).
            "M0 0A0 5 0 0 1 10 0A5 5 0 0 1 10 0L10 10Z",
        ];
        for path in edge_cases {
            let geom =
                build_geometry(&factory, path, SvgFillRule::Winding).expect("edge-case geometry");
            let bounds = unsafe { geom.GetBounds(None) }.expect("bounds");
            assert!(bounds.right > bounds.left, "{path} -> {bounds:?}");
        }

        // Overflowing float ("1e999") must be rejected rather than feeding +inf into Direct2D.
        let geom = build_geometry(&factory, "M0 0L10 10L1e999 20", SvgFillRule::Winding)
            .expect("overflow handled");
        let bounds = unsafe { geom.GetBounds(None) }.expect("bounds");
        assert!(
            bounds.right.is_finite() && bounds.bottom.is_finite(),
            "{bounds:?}"
        );
    }
}

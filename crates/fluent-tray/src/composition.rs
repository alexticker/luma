//! `Windows.UI.Composition` visual tree, shared device-independent `ID2D1Factory1`, soft WinUI 3
//! `DropShadow`, single-pixel `ShapeVisual` hairline border, transparent/solid/high-contrast
//! backdrop switching, single & split-button GPU hover pills, GPU device-lost recovery, and
//! 120fps GPU `MenuPopupThemeTransition` (`LayoutTransition_partial.cpp:532-597`).

use crate::{
    acrylic,
    layout::{
        CONTROL_CORNER_RADIUS, CORNER_RADIUS, RowKind, RowLayout, SPLIT_CHEVRON_W, ShadowPadding,
        item_left_edge,
    },
    theme::{MenuPalette, rgba, supports_host_backdrop},
};
use std::{cell::RefCell, mem::size_of};
use windows::{
    Foundation::{Size, TimeSpan},
    Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat},
    System::{DispatcherQueue, DispatcherQueueController},
    UI::Composition::{
        AnimationIterationBehavior, CompositionBrush, CompositionColorBrush,
        CompositionDrawingSurface, CompositionEffectBrush, CompositionGraphicsDevice,
        CompositionRoundedRectangleGeometry, CompositionShape, CompositionSpriteShape,
        CompositionSurfaceBrush, Compositor, ContainerVisual, Desktop::DesktopWindowTarget,
        DropShadow, ShapeVisual, SpriteVisual,
    },
    Win32::{
        Foundation::{HMODULE, HWND, POINT},
        Graphics::{
            Direct2D::{
                Common::D2D_RECT_F, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_ROUNDED_RECT,
                D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory, ID2D1Factory1,
            },
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0},
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                ID3D11Device,
            },
            Dxgi::IDXGIDevice,
        },
        System::WinRT::{
            Composition::{
                ICompositionDrawingSurfaceInterop, ICompositionGraphicsDeviceInterop,
                ICompositorDesktopInterop, ICompositorInterop,
            },
            CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
    },
};
use windows_core::{Interface, Result, h};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

const OPEN_DURATION_100NS: i64 = 2_500_000; // 250ms (`MenuPopupThemeTransition::s_OpenDuration`)
const HOVER_IN_100NS: i64 = 600_000; // 60ms GPU hover fade-in
const HOVER_OUT_100NS: i64 = 800_000; // 80ms GPU hover fade-out
const CLOSED_RATIO: f32 = 0.5; // `MenuFlyout_Partial.cpp:259`

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HitZone {
    Full,
    Primary,
    Secondary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HitTarget {
    pub(crate) row: usize,
    pub(crate) zone: HitZone,
}

enum RowHighlight {
    Single(ShapeVisual, CompositionColorBrush),
    Split {
        primary: (ShapeVisual, CompositionColorBrush),
        secondary: (ShapeVisual, CompositionColorBrush),
    },
}

impl RowHighlight {
    fn get_parts(&self, zone: HitZone) -> (&ShapeVisual, &CompositionColorBrush) {
        match (self, zone) {
            (Self::Single(sv, b), _) => (sv, b),
            (Self::Split { primary, .. }, HitZone::Primary | HitZone::Full) => {
                (&primary.0, &primary.1)
            }
            (Self::Split { secondary, .. }, HitZone::Secondary) => (&secondary.0, &secondary.1),
        }
    }
}

thread_local! {
    /// Thread-scoped WinRT `DispatcherQueueController` created lazily once if the calling thread
    /// does not already own a `DispatcherQueue` (e.g. Win32 tray host thread vs WinUI 3 UI thread).
    static THREAD_DQ: RefCell<Option<DispatcherQueueController>> = const { RefCell::new(None) };
}

/// Drops the thread-local `DispatcherQueueController` while COM is still initialized.
/// Must be called before `CoUninitialize()` so WinRT objects are never released after apartment
/// teardown (Rust TLS destructors run in FIFO registration order, not LIFO).
pub(crate) fn shutdown_thread_dispatcher_queue() {
    let dq = THREAD_DQ
        .try_with(|slot| slot.borrow_mut().take())
        .ok()
        .flatten();
    drop(dq);
}

fn ensure_dispatcher_queue() -> Result<()> {
    if DispatcherQueue::GetForCurrentThread().is_ok() {
        return Ok(());
    }
    THREAD_DQ.with(|slot| {
        let mut guard = slot.borrow_mut();
        if guard.is_none() {
            let controller = unsafe {
                CreateDispatcherQueueController(DispatcherQueueOptions {
                    dwSize: size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_NONE,
                })?
            };
            *guard = Some(controller);
        }
        Ok(())
    })
}

pub(crate) struct CompPipeline {
    d2d_factory1: ID2D1Factory1,
    _d3d: ID3D11Device,
    _d2d_device: ID2D1Device,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    gfx: CompositionGraphicsDevice,
    acrylic_light: Option<CompositionEffectBrush>,
    acrylic_dark: Option<CompositionEffectBrush>,
    fallback_brush: CompositionColorBrush,
    root: ContainerVisual,
    shadow_visual: SpriteVisual,
    drop_shadow: DropShadow,
    clip_visual: ContainerVisual,
    clip_geom: CompositionRoundedRectangleGeometry,
    acrylic_visual: SpriteVisual,
    content_group: ContainerVisual,
    highlight_layer: ContainerVisual,
    row_highlights: Vec<RowHighlight>,
    content_visual: SpriteVisual,
    border_visual: ShapeVisual,
    border_geom: CompositionRoundedRectangleGeometry,
    border_shape: CompositionSpriteShape,
    border_brush: CompositionColorBrush,
    content_surface: Option<(CompositionDrawingSurface, CompositionSurfaceBrush, i32, i32)>,
    mask_surface: Option<(
        CompositionDrawingSurface,
        CompositionSurfaceBrush,
        i32,
        i32,
        u32,
    )>,
}

impl CompPipeline {
    pub(crate) fn create(hwnd: HWND) -> Result<Self> {
        ensure_dispatcher_queue()?;

        let d3d = create_d3d11_device()?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        let d2d_factory1: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let d2d_device: ID2D1Device = unsafe { d2d_factory1.CreateDevice(&dxgi)? };

        let compositor = Compositor::new()?;
        let desktop_interop: ICompositorDesktopInterop = compositor.cast()?;
        let target = unsafe { desktop_interop.CreateDesktopWindowTarget(hwnd, true)? };

        let comp_interop: ICompositorInterop = compositor.cast()?;
        let gfx = unsafe { comp_interop.CreateGraphicsDevice(&d2d_device)? };

        // Only construct HostBackdropBrush effect graphs on Windows 11 (build >= 22000), and
        // degrade cleanly to `fallback_brush` if the OS rejects `CreateHostBackdropBrush`.
        let (acrylic_light, acrylic_dark) = if supports_host_backdrop() {
            (
                acrylic::create_acrylic_brush(&compositor, false).ok(),
                acrylic::create_acrylic_brush(&compositor, true).ok(),
            )
        } else {
            (None, None)
        };
        let fallback_brush = compositor.CreateColorBrush()?;

        let root = compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;

        let shadow_visual = compositor.CreateSpriteVisual()?;
        let drop_shadow = compositor.CreateDropShadow()?;
        shadow_visual.SetShadow(&drop_shadow)?;

        let clip_visual = compositor.CreateContainerVisual()?;
        let clip_geom = compositor.CreateRoundedRectangleGeometry()?;
        let clip = compositor.CreateGeometricClipWithGeometry(&clip_geom)?;
        clip_visual.SetClip(&clip)?;

        let acrylic_visual = compositor.CreateSpriteVisual()?;
        let content_group = compositor.CreateContainerVisual()?;
        let highlight_layer = compositor.CreateContainerVisual()?;
        let content_visual = compositor.CreateSpriteVisual()?;

        let border_visual = compositor.CreateShapeVisual()?;
        let border_geom = compositor.CreateRoundedRectangleGeometry()?;
        let border_shape = compositor.CreateSpriteShapeWithGeometry(&border_geom)?;
        let border_brush = compositor.CreateColorBrush()?;
        border_shape.SetStrokeBrush(&border_brush)?;
        border_visual
            .Shapes()?
            .Append(&border_shape.cast::<CompositionShape>()?)?;

        let group_children = content_group.Children()?;
        group_children.InsertAtTop(&highlight_layer)?;
        group_children.InsertAtTop(&content_visual)?;

        let clip_children = clip_visual.Children()?;
        clip_children.InsertAtTop(&acrylic_visual)?;
        clip_children.InsertAtTop(&content_group)?;

        let root_children = root.Children()?;
        root_children.InsertAtTop(&shadow_visual)?;
        root_children.InsertAtTop(&clip_visual)?;
        root_children.InsertAtTop(&border_visual)?;

        Ok(Self {
            d2d_factory1,
            _d3d: d3d,
            _d2d_device: d2d_device,
            compositor,
            _target: target,
            gfx,
            acrylic_light,
            acrylic_dark,
            fallback_brush,
            root,
            shadow_visual,
            drop_shadow,
            clip_visual,
            clip_geom,
            acrylic_visual,
            content_group,
            highlight_layer,
            row_highlights: Vec::new(),
            content_visual,
            border_visual,
            border_geom,
            border_shape,
            border_brush,
            content_surface: None,
            mask_surface: None,
        })
    }

    pub(crate) fn d2d_factory(&self) -> Result<ID2D1Factory> {
        self.d2d_factory1.cast()
    }

    pub(crate) fn recover_device(&mut self) -> Result<()> {
        let d3d = create_d3d11_device()?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        let d2d_device: ID2D1Device = unsafe { self.d2d_factory1.CreateDevice(&dxgi)? };
        let gfx_interop: ICompositionGraphicsDeviceInterop = self.gfx.cast()?;
        unsafe { gfx_interop.SetRenderingDevice(&d2d_device)? };

        self._d3d = d3d;
        self._d2d_device = d2d_device;
        self.content_surface = None;
        self.mask_surface = None;

        if supports_host_backdrop() {
            self.acrylic_light = acrylic::create_acrylic_brush(&self.compositor, false).ok();
            self.acrylic_dark = acrylic::create_acrylic_brush(&self.compositor, true).ok();
        } else {
            self.acrylic_light = None;
            self.acrylic_dark = None;
        }
        Ok(())
    }

    pub(crate) fn content_surface(&self) -> Option<&CompositionDrawingSurface> {
        self.content_surface.as_ref().map(|(s, _, _, _)| s)
    }

    pub(crate) fn ensure_surfaces(&mut self, pw: i32, ph: i32, scale: f32) -> Result<()> {
        let (pw, ph) = (pw.max(1), ph.max(1));
        let scale_bits = scale.to_bits();
        let size = Size {
            Width: pw as f32,
            Height: ph as f32,
        };

        if !matches!(self.content_surface, Some((_, _, sw, sh)) if sw == pw && sh == ph) {
            let surf = self.gfx.CreateDrawingSurface(
                size,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                DirectXAlphaMode::Premultiplied,
            )?;
            let brush = self.compositor.CreateSurfaceBrushWithSurface(&surf)?;
            self.content_visual.SetBrush(&brush)?;
            self.content_surface = Some((surf, brush, pw, ph));
        }

        let stroke_px = scale.round().max(1.0) as i32;
        let (mw, mh) = ((pw - stroke_px * 2).max(1), (ph - stroke_px * 2).max(1));
        if !matches!(
            self.mask_surface,
            Some((_, _, sw, sh, sb)) if sw == mw && sh == mh && sb == scale_bits
        ) {
            let surf = self.gfx.CreateDrawingSurface(
                Size {
                    Width: mw as f32,
                    Height: mh as f32,
                },
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                DirectXAlphaMode::Premultiplied,
            )?;
            draw_rounded_mask(&surf, mw, mh, CORNER_RADIUS * scale)?;
            let brush = self.compositor.CreateSurfaceBrushWithSurface(&surf)?;
            self.drop_shadow.SetMask(&brush)?;
            self.mask_surface = Some((surf, brush, mw, mh, scale_bits));
        }
        Ok(())
    }

    fn make_pill(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        corner: f32,
        color: windows::UI::Color,
    ) -> Result<(ShapeVisual, CompositionColorBrush)> {
        let sv = self.compositor.CreateShapeVisual()?;
        let geom = self.compositor.CreateRoundedRectangleGeometry()?;
        geom.SetSize(Vector2 { X: w, Y: h })?;
        geom.SetCornerRadius(Vector2 {
            X: corner,
            Y: corner,
        })?;
        let shape = self.compositor.CreateSpriteShapeWithGeometry(&geom)?;
        let brush = self.compositor.CreateColorBrushWithColor(color)?;
        shape.SetFillBrush(&brush)?;
        sv.Shapes()?.Append(&shape.cast::<CompositionShape>()?)?;
        sv.SetSize(Vector2 { X: w, Y: h })?;
        sv.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        sv.SetOpacity(0.0)?;
        Ok((sv, brush))
    }

    /// Builds per-row GPU `ShapeVisual` hover/pressed pills placed beneath `content_visual`.
    /// `SplitMenuFlyoutItem` rows receive two independent pills (primary + `38 DIP` secondary
    /// chevron button) matching `MenuFlyout_themeresources.xaml:526-556`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync_row_highlights(
        &mut self,
        rows: &[RowLayout],
        item_h: f32,
        dip_w: f32,
        scroll_y: f32,
        scale: f32,
        dark: bool,
        high_contrast: bool,
        rtl: bool,
    ) -> Result<()> {
        let children = self.highlight_layer.Children()?;
        children.RemoveAll()?;
        self.row_highlights.clear();

        let palette = MenuPalette::for_mode(dark, high_contrast);
        let left_edge = item_left_edge();
        let pill_x = (left_edge * scale).round();
        let pill_w = ((dip_w - left_edge * 2.0).max(0.0) * scale)
            .round()
            .max(1.0);
        let pill_h = (item_h * scale).round().max(1.0);
        let split_w = (SPLIT_CHEVRON_W * scale).round().min(pill_w * 0.5).max(1.0);
        let primary_w = (pill_w - split_w).max(1.0);
        let corner = CONTROL_CORNER_RADIUS * scale;

        self.set_scroll_offset(scroll_y, scale)?;

        for row in rows {
            let py = (row.top * scale).round();
            if row.kind == RowKind::Split {
                let (px, sx) = if rtl {
                    (pill_x + split_w, pill_x)
                } else {
                    (pill_x, pill_x + primary_w)
                };
                let primary = self.make_pill(px, py, primary_w, pill_h, corner, palette.hover)?;
                let secondary = self.make_pill(sx, py, split_w, pill_h, corner, palette.hover)?;
                children.InsertAtTop(&primary.0)?;
                children.InsertAtTop(&secondary.0)?;
                self.row_highlights
                    .push(RowHighlight::Split { primary, secondary });
            } else {
                let (sv, brush) =
                    self.make_pill(pill_x, py, pill_w, pill_h, corner, palette.hover)?;
                children.InsertAtTop(&sv)?;
                self.row_highlights.push(RowHighlight::Single(sv, brush));
            }
        }
        Ok(())
    }

    pub(crate) fn set_scroll_offset(&self, scroll_y: f32, scale: f32) -> Result<()> {
        self.highlight_layer.SetOffset(Vector3 {
            X: 0.0,
            Y: -(scroll_y * scale).round(),
            Z: 0.0,
        })
    }

    fn animate_opacity(&self, sv: &ShapeVisual, target: f32, dur_100ns: i64) -> Result<()> {
        let ease = self.compositor.CreateCubicBezierEasingFunction(
            Vector2 { X: 0.0, Y: 0.0 },
            Vector2 { X: 0.0, Y: 1.0 },
        )?;
        let anim = self.compositor.CreateScalarKeyFrameAnimation()?;
        anim.SetDuration(TimeSpan {
            Duration: dur_100ns,
        })?;
        anim.SetIterationBehavior(AnimationIterationBehavior::Count)?;
        anim.SetIterationCount(1)?;
        anim.InsertKeyFrameWithEasingFunction(1.0, target, &ease)?;
        sv.StartAnimation(h!("Opacity"), &anim)?;
        Ok(())
    }

    /// Updates GPU hover/pressed/submenu-opened pills in `dwm.exe` without touching `content_surface`.
    pub(crate) fn update_highlight(
        &self,
        prev_active: Option<HitTarget>,
        hover: Option<HitTarget>,
        pressed: Option<HitTarget>,
        open_sub: Option<HitTarget>,
        dark: bool,
        high_contrast: bool,
    ) -> Result<()> {
        let palette = MenuPalette::for_mode(dark, high_contrast);
        let active = hover.or(open_sub);

        if prev_active != active {
            if let Some(old) = prev_active
                && Some(old) != open_sub
                && let Some(hl) = self.row_highlights.get(old.row)
            {
                let (sv, _) = hl.get_parts(old.zone);
                self.animate_opacity(sv, 0.0, HOVER_OUT_100NS)?;
            }
            if let Some(new) = active
                && let Some(hl) = self.row_highlights.get(new.row)
            {
                let (sv, brush) = hl.get_parts(new.zone);
                let color = if pressed == Some(new) {
                    palette.pressed
                } else {
                    palette.hover
                };
                brush.SetColor(color)?;
                self.animate_opacity(sv, 1.0, HOVER_IN_100NS)?;
            }
        } else if let Some(cur) = active
            && let Some(hl) = self.row_highlights.get(cur.row)
        {
            let (sv, brush) = hl.get_parts(cur.zone);
            let color = if pressed == Some(cur) {
                palette.pressed
            } else {
                palette.hover
            };
            brush.SetColor(color)?;
            sv.StopAnimation(h!("Opacity"))?;
            sv.SetOpacity(1.0)?;
        }

        if let Some(sub) = open_sub
            && Some(sub) != active
            && let Some(hl) = self.row_highlights.get(sub.row)
        {
            let (sv, brush) = hl.get_parts(sub.zone);
            brush.SetColor(palette.hover)?;
            sv.StopAnimation(h!("Opacity"))?;
            sv.SetOpacity(1.0)?;
        }
        Ok(())
    }

    pub(crate) fn clear_target_highlight(&self, target: HitTarget) -> Result<()> {
        if let Some(hl) = self.row_highlights.get(target.row) {
            let (sv, _) = hl.get_parts(target.zone);
            self.animate_opacity(sv, 0.0, HOVER_OUT_100NS)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn layout_and_animate(
        &self,
        card_pw: i32,
        card_ph: i32,
        pad: ShadowPadding,
        scale: f32,
        dark: bool,
        high_contrast: bool,
        transparency: bool,
        open_up: bool,
    ) -> Result<()> {
        let palette = MenuPalette::for_mode(dark, high_contrast);
        let pad_x = pad.x as f32;
        let pad_top = pad.top as f32;
        let pad_bottom = pad.bottom as f32;
        let cw = card_pw as f32;
        let ch = card_ph as f32;
        let corner = CORNER_RADIUS * scale;

        self.root.SetSize(Vector2 {
            X: cw + pad_x * 2.0,
            Y: ch + pad_top + pad_bottom,
        })?;

        let stroke = scale.max(1.0);
        let half = stroke * 0.5;
        let inner_w = (cw - stroke * 2.0).max(1.0);
        let inner_h = (ch - stroke * 2.0).max(1.0);
        let inner_corner = (corner - stroke).max(1.0);

        self.shadow_visual.SetSize(Vector2 {
            X: inner_w,
            Y: inner_h,
        })?;
        self.shadow_visual.SetOffset(Vector3 {
            X: pad_x + stroke,
            Y: pad_top + stroke,
            Z: 0.0,
        })?;
        self.shadow_visual.SetCenterPoint(Vector3 {
            X: 0.0,
            Y: if open_up { inner_h } else { 0.0 },
            Z: 0.0,
        })?;
        self.drop_shadow.SetBlurRadius(17.0 * scale)?;
        self.drop_shadow.SetOffset(Vector3 {
            X: 0.0,
            Y: 8.0 * scale,
            Z: 0.0,
        })?;
        self.drop_shadow.SetColor(palette.shadow)?;

        self.clip_visual.SetSize(Vector2 { X: cw, Y: ch })?;
        self.clip_visual.SetOffset(Vector3 {
            X: pad_x,
            Y: pad_top,
            Z: 0.0,
        })?;
        self.clip_geom.SetCornerRadius(Vector2 {
            X: inner_corner,
            Y: inner_corner,
        })?;
        self.clip_geom.SetSize(Vector2 {
            X: inner_w,
            Y: inner_h,
        })?;
        self.clip_geom.SetOffset(Vector2 {
            X: stroke,
            Y: stroke,
        })?;

        let acrylic_opt = if transparency && !high_contrast {
            if dark {
                self.acrylic_dark.as_ref()
            } else {
                self.acrylic_light.as_ref()
            }
        } else {
            None
        };
        let bg_brush: CompositionBrush = if let Some(fx) = acrylic_opt {
            fx.cast()?
        } else {
            self.fallback_brush.SetColor(palette.fallback_bg)?;
            self.fallback_brush.cast()?
        };
        self.acrylic_visual.SetBrush(&bg_brush)?;
        self.acrylic_visual.SetSize(Vector2 { X: cw, Y: ch })?;
        self.content_group.SetSize(Vector2 { X: cw, Y: ch })?;
        self.highlight_layer.SetSize(Vector2 { X: cw, Y: ch })?;
        self.content_visual.SetSize(Vector2 { X: cw, Y: ch })?;

        let b_corner = (corner - half).max(1.0);
        self.border_visual.SetSize(Vector2 { X: cw, Y: ch })?;
        self.border_visual.SetOffset(Vector3 {
            X: pad_x,
            Y: pad_top,
            Z: 0.0,
        })?;
        self.border_geom.SetCornerRadius(Vector2 {
            X: b_corner,
            Y: b_corner,
        })?;
        self.border_geom.SetSize(Vector2 {
            X: (cw - stroke).max(1.0),
            Y: (ch - stroke).max(1.0),
        })?;
        self.border_geom.SetOffset(Vector2 { X: half, Y: half })?;
        self.border_shape.SetStrokeThickness(stroke)?;
        self.border_brush.SetColor(palette.border)?;

        let dur = TimeSpan {
            Duration: OPEN_DURATION_100NS,
        };
        let ease = self.compositor.CreateCubicBezierEasingFunction(
            Vector2 { X: 0.0, Y: 0.0 },
            Vector2 { X: 0.0, Y: 1.0 },
        )?;
        let start_h = ch * (1.0 - CLOSED_RATIO);
        let inner_start_h = (start_h - stroke * 2.0).max(1.0);
        let init_ty = if open_up {
            ch * CLOSED_RATIO
        } else {
            -ch * CLOSED_RATIO
        };

        let anim_scalar = |from: f32, to: f32| -> Result<_> {
            let a = self.compositor.CreateScalarKeyFrameAnimation()?;
            a.SetDuration(dur)?;
            a.SetIterationBehavior(AnimationIterationBehavior::Count)?;
            a.SetIterationCount(1)?;
            a.InsertKeyFrame(0.0, from)?;
            a.InsertKeyFrameWithEasingFunction(1.0, to, &ease)?;
            Ok(a)
        };

        self.shadow_visual
            .StartAnimation(h!("Scale.Y"), &anim_scalar(1.0 - CLOSED_RATIO, 1.0)?)?;
        self.clip_geom
            .StartAnimation(h!("Size.Y"), &anim_scalar(inner_start_h, inner_h)?)?;
        self.border_geom.StartAnimation(
            h!("Size.Y"),
            &anim_scalar((start_h - stroke).max(1.0), (ch - stroke).max(1.0))?,
        )?;
        if open_up {
            self.clip_geom
                .StartAnimation(h!("Offset.Y"), &anim_scalar(ch - start_h + stroke, stroke)?)?;
            self.border_geom
                .StartAnimation(h!("Offset.Y"), &anim_scalar(ch - start_h + half, half)?)?;
        } else {
            self.clip_geom.StopAnimation(h!("Offset.Y"))?;
            self.clip_geom.SetOffset(Vector2 {
                X: stroke,
                Y: stroke,
            })?;
            self.border_geom.StopAnimation(h!("Offset.Y"))?;
            self.border_geom.SetOffset(Vector2 { X: half, Y: half })?;
        }
        self.content_group
            .StartAnimation(h!("Offset.Y"), &anim_scalar(init_ty, 0.0)?)?;

        Ok(())
    }
}

fn draw_rounded_mask(
    surf: &CompositionDrawingSurface,
    pw: i32,
    ph: i32,
    radius: f32,
) -> Result<()> {
    let interop: ICompositionDrawingSurfaceInterop = surf.cast()?;
    let mut off = POINT::default();
    let dc: ID2D1DeviceContext = unsafe { interop.BeginDraw(None, &mut off)? };
    let res = (|| -> Result<()> {
        unsafe {
            dc.SetDpi(96.0, 96.0);
            dc.SetTransform(&Matrix3x2::identity());
            dc.Clear(Some(&rgba(0, 0, 0, 0.0)));
            let white = dc.CreateSolidColorBrush(&rgba(255, 255, 255, 1.0), None)?;
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: off.x as f32,
                    top: off.y as f32,
                    right: (off.x + pw) as f32,
                    bottom: (off.y + ph) as f32,
                },
                radiusX: radius,
                radiusY: radius,
            };
            dc.FillRoundedRectangle(&rr, &white);
        }
        Ok(())
    })();
    unsafe { interop.EndDraw()? };
    res
}

fn create_d3d11_device() -> Result<ID3D11Device> {
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
    let levels = [D3D_FEATURE_LEVEL_11_0];
    let mut device = None;
    let hr = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            flags,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    };
    if hr.is_ok()
        && let Some(d) = device
    {
        return Ok(d);
    }
    let mut warp = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            flags,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut warp),
            None,
            None,
        )?;
    }
    warp.ok_or_else(|| windows_core::Error::from(windows::Win32::Foundation::E_FAIL))
}

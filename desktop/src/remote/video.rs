//! Own each stream's presenter for as long as its display is mapped. Use the
//! same pixel-aligned tiles for native output, the GPUI fallback and input.
use super::*;
use crate::preferences::{self, MultiDisplayLayout};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Spotlight {
    display_name: Option<String>,
    active: Option<(MultiDisplayLayout, usize)>,
    hover: Option<(usize, Task<()>)>,
    switched: Option<Instant>,
    drag_target: Option<usize>,
}

impl Remote {
    fn scroll_remote(
        &mut self,
        position: Point<Pixels>,
        delta: Option<ScrollDelta>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !w.is_window_active()
            || !self.interactive()
            || self.mouse.paused()
            || (delta.is_none() && !controls::focused(&self.focus, w))
            || (delta.is_none() && !self.locked() && !w.is_window_hovered())
        {
            self.wheel = Default::default();
            return;
        }
        let Some(sid) = self.sid() else { return };
        let at = self.pointer_at(position, w);
        let stream = match at {
            Some(InputEvent::MouseMove { stream, .. }) => Some(stream),
            _ if self.locked() => None,
            _ => {
                self.wheel = Default::default();
                return;
            }
        };
        let settings = preferences::wheel(cx).for_platform(self.platform);
        if let Some(event) = self.wheel.update(sid, stream, settings, delta) {
            self.input(at.into_iter().chain([event]).collect());
        }
        self.wheel.schedule(w, cx, |this, w, cx| {
            this.scroll_remote(w.mouse_position(), None, w, cx);
        });
    }

    pub(super) fn clear_video(&mut self, window: &mut Window) {
        self.pan = Default::default();
        self.spotlight.active = None;
        self.spotlight.hover = None;
        self.set_thumbnail_drag_target(None);
        self.cursor.cancel();
        for stream in 0..MAX_STREAMS {
            self.retire(stream, window);
        }
    }

    fn retire(&mut self, stream: u8, window: &mut Window) {
        self.tiles[stream as usize] = None;
        if let Some(surface) = self.surfaces[stream as usize].take() {
            if let Some(media) = self.media.upgrade() {
                media.stop_decoder(stream);
            }
            surface.retire(window);
            self.dock.clear_frost(window);
        }
    }

    pub(super) fn start_stream(
        &mut self,
        stream: u8,
        first_seq: Option<u32>,
        window: &mut Window,
    ) -> bool {
        let Some(media) = self.media.upgrade() else {
            return false;
        };
        let surface = Surface::new(
            window,
            stream == 0
                && matches!(
                    self.launch.mode,
                    ConnectionMode::Control | ConnectionMode::Watch
                )
                && !self.stitch
                && self.launch.device.view_style != Some(airhand_profile::ViewStyle::Native),
        );
        if let Err(e) = media.start_decoder(stream, &surface, first_seq, self.settings.fps) {
            surface.retire(window);
            self.close_media(window);
            self.phase = Phase::Failed(Problem::failed(e));
            return false;
        }
        self.surfaces[stream as usize] = Some(surface);
        // Media and control use different lanes. The first keyframe may have
        // arrived before the host's Displays or Applications report.
        if let Some(sid) = self.sid() {
            self.send(Command::Keyframe { sid, stream });
        }
        true
    }

    pub(super) fn select_display(&mut self, sid: u32, index: u8, stitch: bool) {
        let Some(display) = self.screens.available.iter().find(|d| d.index == index) else {
            return;
        };
        self.preferred_display = Some(display.name.clone());
        self.stitch = stitch;
        if let Some(request) = self.screens.request(sid, index, stitch) {
            self.stop_annotation();
            self.release();
            self.send(request);
        }
    }

    pub(super) fn set_screens(&mut self, next: DisplayMap, window: &mut Window) {
        if self.terminal.is_some() || self.launch.mode == ConnectionMode::Application {
            return;
        }
        if self.screens.bindings != next.bindings {
            self.stop_annotation();
            if !self.screens.shown.is_empty() {
                self.release();
                self.stop_capture();
            }
        }
        if self.screens.shown != next.shown || self.screens.bindings != next.bindings {
            self.tiles.fill(None);
            self.pan = Default::default();
            self.spotlight.active = None;
            self.spotlight.hover = None;
            self.set_thumbnail_drag_target(None);
        }
        for stream in 0..MAX_STREAMS {
            let i = stream as usize;
            if self.screens.remapped(&next, i) {
                self.retire(stream, window);
            }
            if i < next.shown.len()
                && self.surfaces[i].is_none()
                && !self.start_stream(stream, None, window)
            {
                return;
            }
        }
        // Reapply a selection by name on reconnect/hotplug, but never loop on
        // an acknowledgement where the host chose fewer or different screens.
        let topology_changed = self.screens.available != next.available;
        self.screens = next;
        if self.dock.panel == Some(Panel::Screens) && self.screens.available.len() < 2 {
            self.dock.panel = None;
        }
        if !self.screens.bindings.is_empty()
            && let Some(sid) = self.sid()
        {
            if matches!(
                self.launch.mode,
                ConnectionMode::Control | ConnectionMode::Watch
            ) {
                self.launch.view = self
                    .screens
                    .shown
                    .iter()
                    .map(|d| airhand_proto::session::StreamView::display(d.index))
                    .collect();
            }
            self.send(Command::ViewReady {
                sid,
                shown: self.screens.bindings.clone(),
            });
        }
        if !self.screens.available.is_empty() {
            self.host_notices.displays_available();
        }
        if topology_changed
            && let Some(name) = &self.preferred_display
            && let Some(first) = self
                .screens
                .available
                .iter()
                .find(|d| d.name == *name)
                .or_else(|| self.screens.shown.first())
            && let Some(sid) = self.sid()
            && let Some(request) = self.screens.request(sid, first.index, self.stitch)
        {
            self.send(request);
        }
    }

    /// Cursor hit regions and game pointer locks must stay inside the viewport.
    /// Input coordinates and glass sampling use the *uncropped* tiles instead.
    pub(super) fn visible_tiles(&self, w: &Window) -> Tiles {
        let viewport = self.viewport(w);
        self.input_tiles().map(|tile| tile?.intersection(viewport))
    }

    pub(super) fn input_tiles(&self) -> Tiles {
        let mut tiles = self.tiles;
        if let Some((_, active)) = self.spotlight.active {
            tiles.fill(None);
            tiles[active] = self.tiles[active];
        }
        tiles
    }

    fn thumbnail(&self, position: Point<Pixels>) -> Option<usize> {
        let (_, active) = self.spotlight.active?;
        self.tiles.iter().enumerate().find_map(|(i, tile)| {
            (i != active && tile.is_some_and(|rect| rect.contains(position))).then_some(i)
        })
    }

    pub(super) fn set_thumbnail_drag_target(&mut self, target: Option<usize>) -> bool {
        if self.spotlight.drag_target == target {
            return false;
        }
        self.spotlight.drag_target = target;
        true
    }

    fn spotlight_display(&mut self, stream: usize, cx: &mut Context<Self>) {
        if let Some(display) = self.screens.shown.get(stream) {
            self.spotlight.display_name = Some(display.name.clone());
            self.spotlight.switched = Some(Instant::now());
            self.release();
            cx.notify();
        }
    }

    fn watch_thumbnails(&mut self, stream: usize, w: &mut Window, cx: &mut Context<Self>) {
        let allow = matches!(self.spotlight.active, Some((MultiDisplayLayout::Focus, _)))
            && self
                .spotlight
                .switched
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(240))
            && self.mouse.buttons.is_empty()
            && w.is_window_active();
        if !allow {
            self.spotlight.hover = None;
            return;
        }
        if self
            .spotlight
            .hover
            .as_ref()
            .is_some_and(|(pending, _)| *pending == stream)
        {
            return;
        }
        let task = cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(90))
                .await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.spotlight.hover = None;
                if matches!(this.spotlight.active, Some((MultiDisplayLayout::Focus, _)))
                    && w.is_window_active()
                    && w.is_window_hovered()
                    && !this.dock.blocks(w.mouse_position())
                    && !this.locked()
                    && !this.mouse.paused()
                    && this.mouse.buttons.is_empty()
                    && this.thumbnail(w.mouse_position()) == Some(stream)
                {
                    this.spotlight_display(stream, cx);
                }
            });
        });
        self.spotlight.hover = Some((stream, task));
    }

    pub(super) fn video(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let viewport = self.viewport(window);
        let scale = window.scale_factor();
        let native = self.launch.device.view_style == Some(airhand_profile::ViewStyle::Native);
        let moved = self.pan_frame(viewport, window);
        if let Some(surface) = &self.surfaces[0]
            && surface.set_local_overlay(self.annotation.active())
            && let Some(sid) = self.sid()
        {
            self.send(Command::Keyframe { sid, stream: 0 });
        }
        let pictures = self.surfaces.each_ref().map(|surface| {
            let pic = surface.as_ref()?.picture.as_ref()?;
            Some([pic.width, pic.height])
        });
        let mode = preferences::multi_display_layout(cx);
        let spotlight = if !native
            && self.in_control_mode()
            && !self.annotation.active()
            && self.screens.shown.len() > 1
            && mode != MultiDisplayLayout::Tiled
        {
            let active = self
                .screens
                .shown
                .iter()
                .position(|d| Some(d.name.as_str()) == self.spotlight.display_name.as_deref())
                .unwrap_or(0);
            Some((mode, active))
        } else {
            None
        };
        if self.spotlight.active != spotlight {
            self.spotlight.hover = None;
            self.set_thumbnail_drag_target(None);
            if self.spotlight.active.map(|(_, active)| active)
                != spotlight.map(|(_, active)| active)
            {
                self.release();
            }
            self.spotlight.active = spotlight;
        }
        self.tiles = if let Some((mode, active)) = spotlight {
            viewport.spotlight(mode, active, &self.screens.shown, pictures, scale)
        } else {
            viewport.layout(
                &self.screens.shown,
                pictures,
                scale,
                native.then_some(&mut self.pan),
            )
        };
        let top = viewport.pixels(scale)[1];
        let mut el = div()
            .relative()
            .overflow_hidden()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .items_center()
            .justify_center();
        let mut lost = Vec::new();
        for (i, surface) in self.surfaces.iter_mut().enumerate() {
            let Some(surface) = surface else { continue };
            #[cfg(target_os = "linux")]
            {
                let rect = self.tiles[i]
                    .filter(|_| !native && self.screens.shown.len() == 1)
                    .map(|r| r.pixels(1.));
                if surface.position_underlay(rect, cx) {
                    self.tiles[i] = None;
                    lost.push(i as u8);
                    continue;
                }
            }
            let Some(rect) = self.tiles[i].filter(|r| r.intersection(viewport).is_some()) else {
                surface.place(None, top);
                continue;
            };
            if surface.place(Some(rect.pixels(scale)), top) {
                self.tiles[i] = None;
                lost.push(i as u8);
                continue;
            }
            if let Some(image) = surface.picture.as_ref().and_then(|p| p.image.clone()) {
                el = el.child(
                    div()
                        .absolute()
                        .left(px(rect.left - viewport.left))
                        .top(px(rect.top - viewport.top))
                        .w(px(rect.width))
                        .h(px(rect.height))
                        .child(img(image).object_fit(ObjectFit::Fill).size_full()),
                );
            }
        }
        if !lost.is_empty()
            && let Some(sid) = self.sid()
        {
            self.release();
            for stream in lost {
                self.send(Command::Keyframe { sid, stream });
            }
        }
        if self.tiles.iter().all(Option::is_none) {
            el = el.child(if self.launch.mode == ConnectionMode::Application {
                tr("正在等待远程应用…", "Waiting for the remote application…")
            } else {
                tr("正在等待画面…", "Waiting for video…")
            });
        }
        // Above the picture, inside the clipped input plane and below the
        // toolbar. On Windows this plane is deferred over DirectComposition.
        el = el.children(self.annotation_preview());
        if !self.mouse.buttons.is_empty()
            && !self.locked()
            && let Some(index) = self.spotlight.drag_target
            && let Some(rect) = self.tiles[index]
        {
            el = el.child(
                div()
                    .absolute()
                    .left(px(rect.left - viewport.left))
                    .top(px(rect.top - viewport.top))
                    .w(px(rect.width))
                    .h(px(rect.height))
                    .border_2()
                    .border_color(rgb(0x78adff)),
            );
        }
        self.check_mouse(window);
        // A stationary pointer still moves across the host while panning.
        // Keep remote hover and held-button drags in sync with the new view.
        if moved
            && !self.mouse.paused()
            && self.interactive()
            && let Some(position) = hit_test(&self.tiles, window.mouse_position())
        {
            self.input(vec![position]);
        }
        // One hitbox for all tiles: leaving one screen while dragging must
        // not release the button before the pointer reaches the next screen.
        if self.screens.shown.len() > 1 {
            el = el.child(drag::outside_moves(cx.listener(
                |this, e: &MouseMoveEvent, w, cx| {
                    if !this.mouse.buttons.is_empty()
                        && controls::focused(&this.focus, w)
                        && let Some(at) = this.drag_position(this.drag_client, e.position, w, cx)
                    {
                        this.input(vec![at]);
                    }
                },
            )));
        }
        if cfg!(any(windows, target_os = "macos")) {
            el = el.child(controls::pointer_boundary(cx.listener(
                |this, exited: &bool, w, cx| {
                    this.cursor.left_window = *exited;
                    if this.follows_pointer(w) {
                        let locked = this.keyboard.locked();
                        this.check_keyboard(w, cx);
                        if locked != this.keyboard.locked() {
                            cx.notify();
                        }
                    }
                },
            )));
        }
        el = el
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, w, cx| {
                if (this.mouse.paused() && !this.annotation.active())
                    || (this.dock.blocks(event.position) && !this.locked())
                {
                    this.spotlight.hover = None;
                    this.mouse.stop_motion();
                    if this.set_thumbnail_drag_target(None) {
                        cx.notify();
                    }
                    return;
                }
                let thumbnail = (!this.locked())
                    .then(|| this.thumbnail(event.position))
                    .flatten();
                let held = !this.mouse.buttons.is_empty();
                if this.set_thumbnail_drag_target(if held { thumbnail } else { None }) {
                    cx.notify();
                }
                if let Some(stream) = thumbnail.filter(|_| !held) {
                    this.watch_thumbnails(stream, w, cx);
                    this.mouse.stop_motion();
                    #[cfg(not(windows))]
                    this.refresh_cursor(w, cx);
                    return;
                }
                this.spotlight.hover = None;
                // A raw move has no reliable button snapshot. Only the down/up
                // handlers below may change the set of forwarded presses.
                this.sync_mouse(true, w, cx);
                this.watch_edges(event.position, w, cx);
                #[cfg(not(windows))]
                this.refresh_cursor(w, cx);
                if w.is_window_active()
                    && !this.locked()
                    && !this.annotate_pointer(event.position, None, cx)
                    && let Some(position) = hit_test(&this.tiles, event.position)
                {
                    this.input(vec![position]);
                }
            }))
            .on_mouse_exit(cx.listener(|this, _, _, cx| {
                if !this.locked() {
                    this.wheel = Default::default();
                }
                this.spotlight.hover = None;
                if this.set_thumbnail_drag_target(None) {
                    cx.notify();
                }
                this.pan.stop();
                this.mouse.stop_motion();
            }))
            .on_any_mouse_down(cx.listener(move |this, event: &MouseDownEvent, w, cx| {
                this.cursor.left_window = false;
                if this.dock.blocks(event.position) && !this.locked() {
                    return;
                }
                if this.dock.has_popup() && this.click_away(w, cx) {
                    // The dismissing click belongs to the local UI. Do not
                    // forward a down (or manufacture an up without a down).
                    cx.stop_propagation();
                    return;
                }
                w.focus(&this.focus, cx);
                if this.mouse.buttons.is_empty()
                    && !this.locked()
                    && let Some(stream) = this.thumbnail(event.position)
                {
                    this.spotlight.hover = None;
                    if w.is_window_active() && event.button == MouseButton::Left {
                        this.spotlight_display(stream, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                if this.annotation.active() {
                    if w.is_window_active() && event.button == MouseButton::Left {
                        this.annotate_pointer(event.position, Some(true), cx);
                    }
                    return;
                }
                if event.button == MouseButton::Left
                    && this.viewport(w).contains(event.position)
                    && hit_test(&this.tiles, event.position).is_some()
                    && this.resume_capture(w, cx)
                {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                this.mouse_button(event.button, event.position, true, w, cx);
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, w, cx| {
                this.scroll_remote(event.position, Some(event.delta), w, cx);
            }));
        for button in MouseButton::all() {
            el = el
                .on_mouse_up(
                    button,
                    cx.listener(|this, event, w, cx| this.mouse_up(event, w, cx)),
                )
                .on_mouse_up_out(
                    button,
                    cx.listener(|this, event, w, cx| this.mouse_up(event, w, cx)),
                );
        }
        #[cfg(not(windows))]
        let el = el
            .id("session-video")
            .on_hover(cx.listener(|this, hovered: &bool, w, cx| {
                this.cursor.hovered = *hovered;
                this.refresh_cursor(w, cx);
            }));
        // A composition visual consumes hit tests below it, even though our
        // HWND is mouse-transparent. Keep the video input plane above it and
        // below the toolbar. Occlusion includes the wheel, not just clicks.
        #[cfg(windows)]
        let el = deferred(el.occlude());
        el.into_any_element()
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, w: &Window, cx: &mut Context<Self>) {
        if self.annotation.active() {
            if event.button == MouseButton::Left {
                self.annotate_pointer(event.position, Some(false), cx);
            }
            return;
        }
        self.mouse_button(event.button, event.position, false, w, cx);
    }
}

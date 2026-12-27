//! `wl_touch` protocol handling against a mock Wayland compositor.

#![cfg(target_os = "linux")]

use anti_webui_core::event::{PointerButton, ScrollPhase, ScrollSource, WindowEvent};
use anti_webui_core::geometry::PointF;
use anti_webui_core::layer::{Anchor, Layer, LayerSpec};
use anti_webui_wayland::{Ctx, WaylandHandler, WindowOptions, run};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use wayland_protocols::xdg::shell::server::xdg_wm_base;
use wayland_protocols_wlr::layer_shell::v1::server::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};
use wayland_server::protocol::{
    wl_callback, wl_compositor, wl_output, wl_region, wl_seat, wl_surface, wl_touch,
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, ListeningSocket, New,
    Resource, backend::ClientData,
};

#[derive(Default)]
struct Compositor {
    surface: Option<wl_surface::WlSurface>,
    layer: Option<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    seat: Option<wl_seat::WlSeat>,
    touch: Option<wl_touch::WlTouch>,
    touch_released: bool,
}

struct NoData;
impl ClientData for NoData {}

macro_rules! plain_global {
    ($iface:ty) => {
        impl GlobalDispatch<$iface, ()> for Compositor {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                resource: New<$iface>,
                _: &(),
                init: &mut DataInit<'_, Self>,
            ) {
                init.init(resource, ());
            }
        }
    };
}

plain_global!(wl_compositor::WlCompositor);
plain_global!(xdg_wm_base::XdgWmBase);
plain_global!(zwlr_layer_shell_v1::ZwlrLayerShellV1);

impl GlobalDispatch<wl_seat::WlSeat, ()> for Compositor {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<wl_seat::WlSeat>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let seat = init.init(resource, ());
        seat.capabilities(wl_seat::Capability::Touch);
        state.seat = Some(seat);
    }
}

impl GlobalDispatch<wl_output::WlOutput, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<wl_output::WlOutput>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let output = init.init(resource, ());
        if output.version() >= 4 {
            output.name("DP-1".into());
        }
        output.done();
    }
}

macro_rules! ignore {
    ($($ty:ty),*) => {$(
        impl Dispatch<$ty, ()> for Compositor {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$ty,
                _: <$ty as Resource>::Request,
                _: &(),
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
            }
        }
    )*};
}

ignore!(
    wl_region::WlRegion,
    wl_callback::WlCallback,
    wl_output::WlOutput,
    xdg_wm_base::XdgWmBase,
    zwlr_layer_surface_v1::ZwlrLayerSurfaceV1
);

impl Dispatch<wl_compositor::WlCompositor, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &wl_compositor::WlCompositor,
        request: wl_compositor::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wl_compositor::Request::CreateSurface { id } = request {
            state.surface = Some(init.init(id, ()));
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &wl_surface::WlSurface,
        request: wl_surface::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wl_surface::Request::Frame { callback } = request {
            init.init(callback, ());
        }
    }
}

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        request: zwlr_layer_shell_v1::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_layer_shell_v1::Request::GetLayerSurface { id, .. } = request {
            let layer = init.init(id, ());
            layer.configure(1, 400, 48);
            state.layer = Some(layer);
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &wl_seat::WlSeat,
        request: wl_seat::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wl_seat::Request::GetTouch { id } = request {
            state.touch = Some(init.init(id, ()));
        }
    }
}

impl Dispatch<wl_touch::WlTouch, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &wl_touch::WlTouch,
        request: wl_touch::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wl_touch::Request::Release = request {
            state.touch_released = true;
        }
    }
}

enum Ask {
    Exit,
}

struct Window {
    asks: mpsc::Receiver<Ask>,
    events: mpsc::Sender<WindowEvent>,
}

impl WaylandHandler for Window {
    fn event(&mut self, ctx: &mut Ctx<'_>, event: WindowEvent) {
        let _ = self.events.send(event);
        while let Ok(Ask::Exit) = self.asks.try_recv() {
            ctx.exit();
        }
    }
    fn frame(&mut self, _: &mut Ctx<'_>) {}
    fn deadline(&mut self, _: Instant) -> Option<Instant> {
        None
    }
    fn timer(&mut self, _: &mut Ctx<'_>, _: Instant) {}
    fn woken(&mut self, ctx: &mut Ctx<'_>) {
        while let Ok(Ask::Exit) = self.asks.try_recv() {
            ctx.exit();
        }
    }
}

struct World {
    display: Display<Compositor>,
    socket: ListeningSocket,
    state: Compositor,
    client: Option<Client>,
    asks: mpsc::Sender<Ask>,
    events: mpsc::Receiver<WindowEvent>,
    exited: mpsc::Receiver<()>,
}

impl World {
    fn pump(&mut self) {
        if self.client.is_none()
            && let Some(stream) = self.socket.accept().unwrap()
        {
            self.client = Some(
                self.display
                    .handle()
                    .insert_client(stream, Arc::new(NoData))
                    .unwrap(),
            );
        }
        self.display.dispatch_clients(&mut self.state).unwrap();
        self.display.flush_clients().unwrap();
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let limit = Instant::now() + Duration::from_secs(5);
        while !done(self) {
            assert!(Instant::now() < limit, "timed out waiting for {what}");
            self.pump();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn collect_events(&mut self, what: &str, count: usize) -> Vec<WindowEvent> {
        let mut out = Vec::new();
        self.until(what, |w| {
            out.extend(w.events.try_iter());
            out.len() >= count
        });
        out
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.asks.send(Ask::Exit);
        let limit = Instant::now() + Duration::from_secs(2);
        while self.exited.try_recv().is_err() && Instant::now() < limit {
            self.pump();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn setup() -> World {
    let dir = std::env::temp_dir().join(format!("anti-webui-touch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("wayland-test");
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("lock"));
    let socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
    let display: Display<Compositor> = Display::new().unwrap();
    let dh = display.handle();
    dh.create_global::<Compositor, wl_compositor::WlCompositor, ()>(6, ());
    dh.create_global::<Compositor, xdg_wm_base::XdgWmBase, ()>(5, ());
    dh.create_global::<Compositor, wl_seat::WlSeat, ()>(8, ());
    dh.create_global::<Compositor, wl_output::WlOutput, ()>(4, ());
    dh.create_global::<Compositor, zwlr_layer_shell_v1::ZwlrLayerShellV1, ()>(4, ());
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &path);
        std::env::remove_var("WAYLAND_SOCKET");
    }

    let (ask_tx, ask_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let (exit_tx, exit_rx) = mpsc::channel();

    std::thread::spawn(move || {
        let options = WindowOptions {
            width: 400,
            height: 48,
            layer: Some(LayerSpec {
                layer: Layer::Top,
                anchor: Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
                ..Default::default()
            }),
            ..Default::default()
        };
        let window = Window {
            asks: ask_rx,
            events: event_tx,
        };
        let _ = run(options, window);
        let _ = exit_tx.send(());
    });

    let mut world = World {
        display,
        socket,
        state: Compositor::default(),
        client: None,
        asks: ask_tx,
        events: event_rx,
        exited: exit_rx,
    };
    world.until("touch bound and layer configured", |w| {
        w.state.touch.is_some() && w.state.surface.is_some() && w.state.layer.is_some()
    });
    // Drain initial Resized event.
    world.collect_events("initial resize", 1);
    world
}

#[test]
fn touch_tap_scroll_cancel_and_capability_release() {
    let mut w = setup();
    let surface = w.state.surface.as_ref().unwrap().clone();
    let touch = w.state.touch.as_ref().unwrap().clone();

    // 1. Tap on layer-shell surface (Down -> small Motion -> Up).
    touch.down(1, 100, &surface, 0, 50.0, 20.0);
    touch.frame();
    let evs = w.collect_events("touch down", 2);
    assert!(matches!(
        evs[0],
        WindowEvent::PointerMoved {
            position: PointF { x: 50.0, y: 20.0 },
            ..
        }
    ));
    assert!(matches!(
        evs[1],
        WindowEvent::PointerButton {
            position: PointF { x: 50.0, y: 20.0 },
            button: PointerButton::Primary,
            pressed: true,
            time: 100,
            ..
        }
    ));

    // Second finger is ignored.
    touch.down(2, 105, &surface, 1, 80.0, 20.0);
    touch.motion(106, 1, 120.0, 20.0);
    touch.up(3, 107, 1);
    touch.frame();

    // Small jitter below threshold stays a tap.
    touch.motion(110, 0, 52.0, 22.0);
    touch.frame();
    touch.up(4, 120, 0);
    touch.frame();
    let evs = w.collect_events("touch tap up", 1);
    assert!(matches!(
        evs[0],
        WindowEvent::PointerButton {
            position: PointF { x: 50.0, y: 20.0 },
            button: PointerButton::Primary,
            pressed: false,
            time: 120,
            ..
        }
    ));

    // 2. Drag past threshold transitions to diagonal scroll and lifts on Up.
    touch.down(5, 200, &surface, 0, 100.0, 100.0);
    touch.frame();
    w.collect_events("scroll down", 2);

    touch.motion(210, 0, 88.0, 84.0);
    touch.frame();
    let evs = w.collect_events("scroll began", 3);
    assert!(matches!(
        evs[0],
        WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed: false,
            time: 210,
            ..
        }
    ));
    assert!(matches!(evs[1], WindowEvent::PointerLeft));
    assert!(matches!(
        evs[2],
        WindowEvent::Scroll {
            delta_x,
            delta_y,
            source: ScrollSource::Unknown,
            phase: ScrollPhase::Began,
            time: 210,
            ..
        } if (delta_x - 12.0).abs() < 0.01 && (delta_y - 16.0).abs() < 0.01
    ));

    touch.motion(220, 0, 83.0, 74.0);
    touch.frame();
    let evs = w.collect_events("scroll moved", 1);
    assert!(matches!(
        evs[0],
        WindowEvent::Scroll {
            delta_x,
            delta_y,
            source: ScrollSource::Unknown,
            phase: ScrollPhase::Moved,
            time: 220,
            ..
        } if (delta_x - 5.0).abs() < 0.01 && (delta_y - 10.0).abs() < 0.01
    ));

    touch.up(6, 230, 0);
    touch.frame();
    let evs = w.collect_events("scroll lifted", 1);
    assert!(matches!(
        evs[0],
        WindowEvent::Scroll {
            source: ScrollSource::Unknown,
            phase: ScrollPhase::Lifted { fling: true },
            time: 230,
            ..
        }
    ));

    // 3. Cancel while pressed releases button and sends PointerLeft.
    touch.down(7, 300, &surface, 0, 40.0, 10.0);
    touch.frame();
    w.collect_events("cancel down", 2);

    touch.cancel();
    let evs = w.collect_events("touch cancel", 2);
    assert!(matches!(
        evs[0],
        WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed: false,
            ..
        }
    ));
    assert!(matches!(evs[1], WindowEvent::PointerLeft));

    // 4. Removing Capability::Touch releases wl_touch.
    w.state
        .seat
        .as_ref()
        .unwrap()
        .capabilities(wl_seat::Capability::empty());
    w.until("touch released", |w| w.state.touch_released);
}

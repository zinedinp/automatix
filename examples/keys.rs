//! A window that feeds its keyboards, mice and touch screens to the hub
//! through the winit adapter and prints what arrives: to check a backend
//! (Windows, macOS, X11, Wayland).
//!
//! Keys, mouse buttons, the wheel and touches are printed as they come;
//! mouse motion once a second, summed per device.
//!
//! - `--seconds=N`: close after N seconds.
//! - On Linux winit takes Wayland when it can. To try X11 under a Wayland
//!   session (`XWayland`), start it with `WAYLAND_DISPLAY` unset:
//!   `env -u WAYLAND_DISPLAY cargo run --example keys --features x11,wayland,keyboard,touch`.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use automatix::{Automatix, Delivery, DeviceId, Event, Mode};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

/// How often summed mouse motion is printed.
const MOTION_EVERY: Duration = Duration::from_secs(1);

struct App {
    hub: Automatix,
    end: Instant,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    motion: Vec<(DeviceId, f64, f64)>,
    next_motion: Instant,
}

impl App {
    /// Prints what the hub has, motion summed until it is due.
    fn print(&mut self) {
        for event in self.hub.drain().collect::<Vec<_>>() {
            match event {
                Event::Added(id) => match self.hub.device(id) {
                    Some(d) => println!("added {id:?}: {:?} {:?}", d.kind, d.name),
                    None => println!("added {id:?}"),
                },
                Event::MouseMotion { device, dx, dy, .. } => {
                    match self.motion.iter_mut().find(|m| m.0 == device) {
                        Some(m) => (m.1, m.2) = (m.1 + dx, m.2 + dy),
                        None => self.motion.push((device, dx, dy)),
                    }
                }
                Event::Key { .. }
                | Event::MouseButton { .. }
                | Event::MouseWheel { .. }
                | Event::Touch { .. }
                | Event::Removed(_)
                | Event::UnclaimedActivity(_) => println!("{event:?}"),
                _ => {}
            }
        }
        if Instant::now() >= self.next_motion {
            for (device, dx, dy) in self.motion.drain(..) {
                println!("motion {device:?}: {dx:+.0} {dy:+.0}");
            }
            self.next_motion = Instant::now() + MOTION_EVERY;
        }
    }

    /// Fills the window grey, so a Wayland compositor shows it.
    fn paint(&mut self) {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return;
        };
        let size = window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        if surface.resize(width, height).is_err() {
            return;
        }
        if let Ok(mut buffer) = surface.buffer_mut() {
            buffer.fill(0x0030_3030);
            let _ = buffer.present();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("automatix keys: type, click, scroll, touch")
            .with_inner_size(winit::dpi::LogicalSize::new(480.0, 270.0));
        let window = Rc::new(
            event_loop
                .create_window(attributes)
                .expect("a window to take input"),
        );
        let context = softbuffer::Context::new(window.clone()).expect("a display to draw on");
        self.surface = softbuffer::Surface::new(&context, window.clone()).ok();
        self.window = Some(window);
        println!("backend: {}", backend(event_loop));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.paint(),
            WindowEvent::Focused(focused) => println!("focus: {focused}"),
            event => self.hub.feed_window_event(&event),
        }
    }

    fn device_event(
        &mut self,
        _: &ActiveEventLoop,
        id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        self.hub.feed_device_event(id, &event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.print();
        if Instant::now() >= self.end {
            event_loop.exit();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(100),
        ));
    }
}

/// The windowing system winit chose.
fn backend(event_loop: &ActiveEventLoop) -> &'static str {
    #[cfg(all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ))]
    {
        #[cfg(feature = "wayland")]
        if winit::platform::wayland::ActiveEventLoopExtWayland::is_wayland(event_loop) {
            return "Wayland";
        }
        #[cfg(feature = "x11")]
        if winit::platform::x11::ActiveEventLoopExtX11::is_x11(event_loop) {
            return "X11";
        }
    }
    let _ = event_loop;
    std::env::consts::OS
}

fn main() {
    let seconds = std::env::args()
        .find_map(|a| a.strip_prefix("--seconds=").and_then(|s| s.parse().ok()))
        .unwrap_or(3600);
    let hub = Automatix::builder()
        .mode(Mode::Shared)
        .delivery(Delivery::Poll)
        .build()
        .expect("one hub per process");
    let mut app = App {
        hub,
        end: Instant::now() + Duration::from_secs(seconds),
        window: None,
        surface: None,
        motion: Vec::new(),
        next_motion: Instant::now() + MOTION_EVERY,
    };
    let event_loop = EventLoop::new().expect("a windowing system");
    event_loop.run_app(&mut app).expect("the event loop to run");
}

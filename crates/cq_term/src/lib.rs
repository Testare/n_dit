pub mod animation;
pub mod base_ui;
pub mod board_ui;
pub mod configuration;
pub mod demo;
pub mod dialog_ui;
mod fx;
pub mod input_event;
mod key_map;
pub mod layout;
pub mod linkage;
pub mod main_ui;
pub mod nf; // This should become a plugin in n_dit later once we no longer depend on demo for scene setup.
pub mod node_ui;
mod render;
mod tutorial_ui;

use bevy::diagnostic::FrameCount;
use bevy::time::{Real, Stopwatch, Time};
use charmi::{CharmiActor, CharmiAnimation, CharmiImage, CharmiLoader, CharmiaLoader};
use game_core::NDitCoreSet;
pub use key_map::{KeyMap, Submap};

pub mod prelude {
    pub use bevy_query_ext::prelude::*;
    pub use game_core::prelude::*;

    pub use super::input_event::{CrosstermEvent, KeyEvent, MouseEvent};
}

use std::io::stdout;
use std::panic;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use crossterm::execute;
use input_event::{CrosstermEvent, MouseEventTty, MouseLastPositionTty, sys_mouse_tty};
use prelude::*;

use self::configuration::DrawConfiguration;

#[derive(Debug)]
pub struct CharmiePlugin;

// TODO split between charmi/bevy and rename to CqTermPlugin
impl Plugin for CharmiePlugin {
    fn build(&self, app: &mut App) {
        // TODO atty check
        app.init_resource::<TermConfig>()
            .init_resource::<TermEventListener>()
            .init_resource::<TerminalWindow>()
            .init_resource::<fx::Fx>()
            .init_resource::<DrawConfiguration>()
            .init_resource::<MouseLastPositionTty>()
            .init_asset::<CharmiAnimation>()
            .init_asset::<CharmiActor>()
            .init_asset::<CharmiImage>()
            .init_asset_loader::<CharmiaLoader>()
            .init_asset_loader::<CharmiLoader>()
            .add_plugins((
                animation::AnimationPlugin,
                base_ui::BaseUiPlugin,
                board_ui::BoardUiPlugin,
                dialog_ui::DialogUiPlugin,
                layout::TaffyTuiLayoutPlugin,
                main_ui::MainUiPlugin,
                node_ui::NodeUiPlugin,
                render::RenderTtyPlugin,
                tutorial_ui::TutorialUiPlugin,
            ))
            .add_message::<CrosstermEvent>()
            .add_message::<KeyEvent>()
            .add_message::<MouseEvent>()
            .add_message::<MouseEventTty>()
            .add_systems(PreUpdate, sys_mouse_tty)
            .add_systems(Startup, fx::sys_init_fx)
            .add_systems(First, term_event_listener.in_set(NDitCoreSet::RawInputs))
            .add_systems(Update, terminal_size_adjustment)
            .add_systems(Last, exit_key);
    }
}

#[derive(Debug, Resource, getset::Setters, getset::Getters, getset::CopyGetters)]
pub struct TerminalWindow {
    #[getset(get_copy = "pub", set = "pub")]
    render_target: Option<Entity>,
    #[getset(get = "pub", set)]
    size: UVec2,
}

#[derive(Resource)]
struct TermConfig {
    exit_key: char,
}

#[derive(Deref, Resource)]
struct TermEventListener {
    rx: Mutex<Receiver<crossterm::event::Event>>,
}

impl TerminalWindow {
    pub fn width(&self) -> usize {
        self.size.x as usize
    }

    pub fn height(&self) -> usize {
        self.size.y as usize
    }

    fn new() -> std::io::Result<TerminalWindow> {
        Self::reset_terminal_on_panic();
        Self::set_terminal_state()?;
        let (size_width, size_height) = crossterm::terminal::size()?;
        Ok(TerminalWindow {
            render_target: None,
            size: UVec2 {
                x: size_width as u32,
                y: size_height as u32,
            },
        })
    }

    fn reset_terminal_state() -> std::io::Result<()> {
        crossterm::terminal::disable_raw_mode()?;
        execute!(
            stdout(),
            crossterm::cursor::Show,
            crossterm::terminal::LeaveAlternateScreen,
            crossterm::event::DisableMouseCapture
        )?;
        Ok(())
    }

    fn set_terminal_state() -> std::io::Result<()> {
        execute!(
            stdout(),
            crossterm::cursor::Hide,
            crossterm::terminal::EnterAlternateScreen,
            crossterm::terminal::SetTitle("Common Quest"),
            crossterm::event::EnableMouseCapture
        )?;
        crossterm::terminal::enable_raw_mode()?;
        Ok(())
    }

    fn reset_terminal_on_panic() {
        let default_hook = panic::take_hook();
        panic::set_hook(Box::new(move |panic_info| {
            log::error!(
                "Panic occurred\n{:#?}\n\nAttempting to reset terminal",
                panic_info
            );

            match Self::reset_terminal_state() {
                Ok(()) => {
                    log::info!("Successfully reset terminal")
                },
                Err(e) => {
                    log::error!("Failure resetting terminal: {:#?}", e)
                },
            }
            default_hook(panic_info)
        }))
    }
}

impl Default for TermConfig {
    fn default() -> Self {
        TermConfig { exit_key: 'q' }
    }
}

impl Default for TermEventListener {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let duration = Duration::from_millis(100);
            loop {
                match crossterm::event::poll(duration) {
                    Ok(false) => {},
                    Err(e) => {
                        log::error!(
                            "Error occurred in crossterm listening thread while polling: {:?}",
                            e
                        );
                        break;
                    },
                    Ok(true) => {
                        match crossterm::event::read() {
                            Ok(event) => {
                                match tx.send(event) {
                                    Ok(()) => {},
                                    Err(mpsc::SendError(_)) => {
                                        // Other end is dead, close this thread
                                        break;
                                    },
                                }
                            },
                            Err(e) => {
                                log::error!("Error occurred reading crossterm events {:?}", e);
                                break;
                            },
                        }
                    },
                }
            }
        });
        TermEventListener { rx: Mutex::new(rx) }
    }
}

impl Default for TerminalWindow {
    fn default() -> Self {
        Self::new().unwrap()
    }
}

impl Drop for TerminalWindow {
    fn drop(&mut self) {
        match Self::reset_terminal_state() {
            Ok(()) => {
                log::info!("Successfully reset terminal from Drop")
            },
            Err(e) => {
                log::error!("Failure resetting terminal from Drop: {:#?}", e)
            },
        }
    }
}

// Systems

fn exit_key(
    res_time: Res<Time<Real>>,
    res_framecount: Res<FrameCount>,
    term_config: Res<TermConfig>,
    mut ev_key: MessageReader<KeyEvent>,
    mut exit: MessageWriter<bevy::app::AppExit>,
    mut local_stopwatch: Local<Option<Stopwatch>>,
) {
    let stopwatch = local_stopwatch.get_or_insert_with(Stopwatch::new);
    stopwatch.tick(res_time.delta());

    for input_event::KeyEvent { code, .. } in ev_key.read() {
        if *code == input_event::KeyCode::Char(term_config.exit_key) {
            let time = stopwatch.elapsed();
            let framecount = res_framecount.0;
            let time_per_frame = time / framecount;
            log::debug!(
                "Total time: {} second/{framecount} frames ({} FPS)",
                time.as_secs_f64(),
                1.0 / time_per_frame.as_secs_f64()
            );
            exit.write(bevy::app::AppExit::Success);
        }
    }
}

/// Writes out crossterm events
/// KeyEvent and MouseEvent are written as their own events,
/// the rest are written as crossterm::event::Event's (but we
/// provide "CrosstermEvent" as a convenient way to refer to them)
fn term_event_listener(
    term_listener: Res<TermEventListener>,
    mut ev_crossterm: MessageWriter<CrosstermEvent>,
    mut ev_mouse: MessageWriter<MouseEvent>,
    mut ev_key: MessageWriter<KeyEvent>,
) {
    let lock = term_listener.try_lock();
    match lock {
        Ok(rx) => {
            loop {
                match rx.try_recv() {
                    Ok(crossterm::event::Event::Mouse(mouse_event)) => {
                        ev_mouse.write(MouseEvent(mouse_event));
                    },
                    Ok(crossterm::event::Event::Key(key_event)) => {
                        ev_key.write(key_event.into());
                    },
                    Ok(event) => {
                        ev_crossterm.write(CrosstermEvent(event));
                    },
                    Err(TryRecvError::Empty) => {
                        break;
                    },
                    Err(TryRecvError::Disconnected) => {
                        log::error!("Thread sending input events unexpected closed");
                        break;
                        // TODO attempt error recovery here
                    },
                }
            }
        },
        Err(e) => {
            log::error!("Error with mutex in term_event_listener system: {:?}", e)
        },
    }
}

fn terminal_size_adjustment(
    mut inputs: MessageReader<CrosstermEvent>,
    mut window: ResMut<TerminalWindow>,
) {
    for input in inputs.read() {
        if let crossterm::event::Event::Resize(width, height) = **input {
            window.set_size(UVec2 {
                x: width as u32,
                y: height as u32,
            });
        }
    }
}

//! The Dynamic Island: what it does (`Island`) and what it looks like
//! (`view`). Nothing here touches the platform: facts come in as a `Model`,
//! wishes go out as `Effect`s, and the picture is a `Scene`.
#![forbid(unsafe_code)]

mod behaviour;
mod cards;
mod dock;
mod menu;
mod model;
mod motion;
mod panel;
mod start;
mod told;
mod view;
mod written;

pub use behaviour::{Effect, Frame, Island, Key, MARGIN, SHOULDER};
pub use dock::{CornerIcon, Dock, DockEffect, DockFrame, DockModel, Says, Status, listed};
pub use menu::{Arrange, Do, Menu, MenuAt, MenuEffect, MenuFacts, MenuFrame, MenuOf, Switch, WIDTH as MENU_WIDTH, place as menu_place};
pub use model::{Answer, Battery, Frames, Kind, Logo, Lyrics, Model, Peek, Process, Shelved, TimerMode, Timers, Volume, Wall, Walls};
pub use motion::eager;
pub use panel::{BODY as PANEL_BODY, Panel, PanelEffect, PanelFrame, PanelKind, PanelModel};
pub use start::{BODY as START_BODY, Leave, Start, StartEffect, StartFrame, StartModel};
pub use told::{Lock, Told, output_name};
pub use view::{Action, Hit, Quick, theme_drop};
pub use written::find_in;

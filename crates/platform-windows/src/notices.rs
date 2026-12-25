//! What programs have told, read through Windows' own notification listener.
//! Nothing of it is written down anywhere. Windows says nothing to programs
//! without a package when something new comes, so it is asked now and then.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use hdx_core::panel::Notice;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::core::Result;

use crate::{News, Post, log, spawn};

enum Ask {
    /// Look now, and often from now on or not.
    Often(bool),
    Drop(u32),
    Clear,
}

/// Reads until it is dropped.
pub struct Reader(Sender<Ask>);

const OFTEN: Duration = Duration::from_millis(1_500);
const SELDOM: Duration = Duration::from_secs(12);
/// More than that nobody reads.
const MOST: usize = 60;

impl Reader {
    pub fn start(post: Post) -> Self {
        let (tx, asked) = channel();
        spawn("notices", move || {
            let Ok(l) = UserNotificationListener::Current().inspect_err(|e| log::write(&format!("notices: {e}"))) else {
                return post.send(News::Notices(None));
            };
            let (mut often, mut said, mut last) = (false, false, None);
            loop {
                // Only somebody who opens the panel is worth a question.
                let access = match l.GetAccessStatus() {
                    Ok(Access::Unspecified) if often => l.RequestAccessAsync().and_then(|a| a.join()),
                    a => a,
                };
                let now = if access == Ok(Access::Allowed) {
                    read(&l)
                        .inspect_err(|e| {
                            if !std::mem::replace(&mut said, true) {
                                log::write(&format!("notices: {e}"));
                            }
                        })
                        .ok()
                } else {
                    if often && !std::mem::replace(&mut said, true) {
                        log::write(&format!("notices: access {access:?}"));
                    }
                    None
                };
                if last.as_ref() != Some(&now) {
                    last = Some(now.clone());
                    post.send(News::Notices(now));
                }
                match asked.recv_timeout(if often { OFTEN } else { SELDOM }) {
                    Ok(Ask::Often(on)) => (often, said) = (on, false),
                    Ok(Ask::Drop(id)) => drop(l.RemoveNotification(id)),
                    Ok(Ask::Clear) => drop(l.ClearNotifications()),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Self(tx)
    }

    pub fn often(&self, on: bool) {
        let _ = self.0.send(Ask::Often(on));
    }

    pub fn remove(&self, id: u32) {
        let _ = self.0.send(Ask::Drop(id));
    }

    pub fn clear(&self) {
        let _ = self.0.send(Ask::Clear);
    }
}

fn read(l: &UserNotificationListener) -> Result<Vec<Notice>> {
    let all = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut out: Vec<Notice> = all.into_iter().filter_map(|n| one(&n).ok()).collect();
    out.sort_by_key(|n| std::cmp::Reverse((n.at, n.id)));
    out.truncate(MOST);
    Ok(out)
}

fn one(n: &UserNotification) -> Result<Notice> {
    let words = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()?;
    let mut words = words.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string_lossy().trim().to_owned()).filter(|t| !t.is_empty());
    let info = n.AppInfo();
    let app = info.as_ref().ok().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string_lossy()).unwrap_or_default();
    let id = info.ok().and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string_lossy()).filter(|s| !s.is_empty());
    /// Windows counts in tenths of microseconds since 1601.
    const FROM_1601: i64 = 11_644_473_600;
    Ok(Notice {
        id: n.Id()?,
        app,
        target: id.map(|i| format!("shell:AppsFolder\\{i}")).unwrap_or_default(),
        title: words.next().unwrap_or_default(),
        body: words.collect::<Vec<_>>().join("\n"),
        at: n.CreationTime()?.universal_time / 10_000_000 - FROM_1601,
    })
}

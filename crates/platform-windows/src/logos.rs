//! The logos on the AI tab. The six that come first are inside the program,
//! made from the owners' own files; any other is fetched once, then kept
//! beside the settings.
//!
//! Google's icon service gets to know the site's name and nothing else; most
//! of these sites turn away everything that isn't a browser.

use hdx_renderer::Picture;
use std::path::{Path, PathBuf};

use crate::net::Net;
use crate::{News, Post, log, pictures, spawn};

/// Larger than any tile on any screen so far.
const PIXELS: u32 = 256;
const MOST: usize = 1 << 20;

/// Reads or fetches the logos of `hosts`; each comes as `News::Logo`.
pub fn read(post: Post, dir: PathBuf, hosts: Vec<String>) {
    spawn("logos", move || {
        // Those that are here already don't wait for the others.
        let missing: Vec<String> = hosts
            .into_iter()
            .filter(|h| match built_in(h).and_then(picture).or_else(|| std::fs::read(file(&dir, h)).ok().and_then(|b| picture(&b))) {
                Some(p) => {
                    post.send(News::Logo(h.clone(), p));
                    false
                }
                None => true,
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let net = match Net::new() {
            Ok(c) => c,
            Err(e) => return log::write(&format!("logos: {e}")),
        };
        for h in missing {
            let url = format!("https://www.google.com/s2/favicons?domain={h}&sz={PIXELS}");
            let got = net.bytes(&url, MOST, 8).inspect_err(|e| log::write(&format!("logo of {h}: {e}"))).ok().and_then(|b| Some((picture(&b)?, b)));
            if let Some((p, bytes)) = got {
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = std::fs::write(file(&dir, &h), bytes) {
                    log::write(&format!("logo of {h} not kept: {e}"));
                }
                post.send(News::Logo(h, p));
            } else {
                post.send(News::NoLogo(h));
            }
        }
    });
}

/// The logos that come with the program, 256 pixels square. Trademarks of
/// their owners, shown only to mark the button that opens their page; see
/// THIRD_PARTY_NOTICES.md.
pub fn built_in(host: &str) -> Option<&'static [u8]> {
    Some(match host {
        "claude.ai" => include_bytes!("../../../assets/logos/claude.ai.png"),
        "chatgpt.com" => include_bytes!("../../../assets/logos/chatgpt.com.png"),
        "gemini.google.com" => include_bytes!("../../../assets/logos/gemini.google.com.png"),
        "grok.com" => include_bytes!("../../../assets/logos/grok.com.png"),
        "www.perplexity.ai" => include_bytes!("../../../assets/logos/www.perplexity.ai.png"),
        "www.kimi.com" => include_bytes!("../../../assets/logos/www.kimi.com.png"),
        _ => return None,
    })
}

/// `Link::read` lets only letters, digits, dots and dashes into a host.
fn file(dir: &Path, host: &str) -> PathBuf {
    dir.join(format!("{host}.logo"))
}

/// Tiny ones look worse than a letter.
fn picture(bytes: &[u8]) -> Option<Picture> {
    pictures::decode(bytes, PIXELS).ok().filter(|p| p.width >= 32 && p.height >= 32)
}

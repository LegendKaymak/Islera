//! Rank PNG variants of the manifest's exact logo, independently of the shell.
pub(super) fn rank(stem: &str, name: &str) -> Option<(u8, u32)> {
    let name = name.to_ascii_lowercase();
    let tail = name.strip_suffix(".png")?.strip_prefix(&stem.to_ascii_lowercase())?;
    if tail.is_empty() {
        return Some((0, 44));
    }
    let (mut kind, mut size) = (0, 44);
    for part in tail.strip_prefix('.')?.split(['_', '.']) {
        match part {
            "altform-unplated" => kind = 2,
            "altform-lightunplated" => kind = 1,
            _ => {
                size = if let Some(v) = part.strip_prefix("targetsize-") { v.parse().ok()? } else { part.strip_prefix("scale-")?.parse::<u32>().ok()?.checked_mul(44)? / 100 };
                if !(1..=4096).contains(&size) {
                    return None;
                }
            }
        }
    }
    Some((kind, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_highest_resolution_unplated_variant() {
        let best = [
            "Logo.png",
            "Logo.targetsize-512.png",
            "Logo.targetsize-32_altform-unplated.png",
            "Logo.altform-unplated_targetsize-256.PNG",
            "Logo.scale-400.png",
            "Logo.targetsize-512_altform-lightunplated.png",
        ]
        .into_iter()
        .filter_map(|name| rank("logo", name))
        .max();
        assert_eq!(best, Some((2, 256)));
        assert_eq!(rank("Logo", "Logo.scale-200_altform-unplated.png"), Some((2, 88)));
    }

    #[test]
    fn never_substitute_a_sibling_app_or_a_contrast_variant() {
        for name in [
            "MailBeta.targetsize-256_altform-unplated.png",
            "Calendar.png",
            "Mail.contrast-white_scale-400.png",
            "Mail.targetsize-0.png",
            "Mail.scale-4294967295.png",
            "Mail.targetsize-128.jpg",
            "Mail.Other.png",
        ] {
            assert_eq!(rank("Mail", name), None);
        }
    }
}

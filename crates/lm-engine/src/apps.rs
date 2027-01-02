//! "Always play this app on that strip."
//!
//! The session manager links app streams, so we do not link them ourselves: we
//! tell it where a stream belongs through `target.object` metadata. It only
//! restores a saved target when a stream is created, so a stream that fell back
//! to the default while the mixer restarted stays there unless we say again.

use std::collections::{BTreeMap, HashMap};

use lm_protocol::{AppRoute, StripId, StripKind, StripState};

use crate::registry::{GraphModel, NodeInfo};

pub type Rules = BTreeMap<String, StripId>;

/// Some native PipeWire streams only advertise node.name. Never use
/// media.name here (it may contain song titles or other private text).
pub fn key(node: &NodeInfo) -> &str {
    if node.app.is_empty() {
        &node.name
    } else {
        &node.app
    }
}

/// A stream some app is playing sound through (not one of our own).
pub fn is_app_stream(node: &NodeInfo) -> bool {
    node.media_class == "Stream/Output/Audio"
        && !node.name.starts_with("lm.")
        && !key(node).trim().is_empty()
}

/// Every app that is playing or has a rule, sorted by name.
pub fn list(model: &GraphModel, rules: &Rules) -> Vec<AppRoute> {
    // An assignment is a request. List the actual destinations separately,
    // including multiple streams or a manual move in another control panel.
    // Description is a display label, not an identity. Disambiguate
    // matching labels even if only one of those outputs is linked.
    let mut labels = HashMap::new();
    for sink in model
        .nodes
        .values()
        .filter(|n| n.media_class == "Audio/Sink")
    {
        *labels.entry(&sink.description).or_insert(0usize) += 1;
    }
    let mut targets = BTreeMap::<&str, std::collections::BTreeSet<String>>::new();
    // Count nodes, not links (usually one link per channel). A stream can be
    // unlinked or split, and distinct sinks can have the same display name.
    let mut matches = HashMap::new();
    for link in model.links.values() {
        let (Some(stream), Some(sink)) = (
            model.nodes.get(&link.output_node),
            model.nodes.get(&link.input_node),
        ) else {
            continue;
        };
        if is_app_stream(stream) && sink.media_class == "Audio/Sink" {
            if let Some(strip) = rules.get(key(stream)) {
                let linked = sink.name == format!("lm.strip.{strip}");
                *matches.entry(stream.id).or_insert(true) &= linked;
            }
            targets
                .entry(key(stream))
                .or_default()
                .insert(if labels[&sink.description] > 1 {
                    format!("{} · node #{}", sink.description, sink.id)
                } else {
                    sink.description.clone()
                });
        }
    }
    let mut counts: BTreeMap<&str, (usize, usize)> =
        rules.keys().map(|name| (name.as_str(), (0, 0))).collect();
    for node in model.nodes.values().filter(|n| is_app_stream(n)) {
        let (open, routed) = counts.entry(key(node)).or_default();
        *open += 1;
        *routed += usize::from(matches.get(&node.id) == Some(&true));
    }
    counts
        .into_iter()
        .map(|(name, (streams, on_strip))| AppRoute {
            name: name.to_string(),
            strip: rules.get(name).copied(),
            playing: streams > 0,
            streams,
            on_strip,
            targets: targets
                .remove(name)
                .unwrap_or_default()
                .into_iter()
                .collect(),
        })
        .collect()
}

/// Use the most recently announced virtual sink during a graph rebuild.
pub fn destination(
    model: &GraphModel,
    rules: &Rules,
    strips: &[StripState],
    stream: &NodeInfo,
) -> Option<u64> {
    if !is_app_stream(stream) {
        return None;
    }
    let id = *rules.get(key(stream))?;
    let strip = strips
        .iter()
        .find(|s| s.id == id && s.kind == StripKind::Virtual)?;
    let name = strip.node_base();
    model
        .nodes
        .values()
        .filter(|n| n.name == name && n.media_class == "Audio/Sink" && n.serial != 0)
        .map(|n| n.serial)
        .max()
}

/// Streams that must be (re)pointed: `(stream node id, target sink serial)`.
/// `sent` remembers what each stream was already told, so nothing is repeated.
pub fn pending_moves(
    model: &GraphModel,
    rules: &Rules,
    strips: &[StripState],
    sent: &HashMap<u32, u64>,
) -> Vec<(u32, u64)> {
    model
        .nodes
        .values()
        .filter_map(|stream| {
            let serial = destination(model, rules, strips, stream)?;
            (sent.get(&stream.id) != Some(&serial)).then_some((stream.id, serial))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(nodes: &[(u32, u64, &str, &str, &str)]) -> GraphModel {
        let mut m = GraphModel::default();
        for &(id, serial, name, class, app) in nodes {
            m.nodes.insert(
                id,
                NodeInfo {
                    id,
                    serial,
                    name: name.into(),
                    description: name.into(),
                    media_class: class.into(),
                    app: app.into(),
                    pcm_device: None,
                },
            );
        }
        m
    }

    fn stream(id: u32, app: &'static str) -> (u32, u64, &'static str, &'static str, &'static str) {
        (id, u64::from(id) + 1000, app, "Stream/Output/Audio", app)
    }

    fn strip(id: StripId, kind: StripKind) -> StripState {
        StripState {
            id,
            kind,
            label: "Test".into(),
            hw_key: None,
            hw_label: None,
            online: true,
            hw_present: true,
            gain_db: 0.0,
            mute: false,
            solo: false,
            denoise: false,
            routes: Default::default(),
            gate: Default::default(),
            comp: Default::default(),
            eq: Default::default(),
            channels: None,
        }
    }

    fn rules(list: &[(&str, StripId)]) -> Rules {
        list.iter().map(|(a, s)| (a.to_string(), *s)).collect()
    }

    const BROWSER: (u32, u64, &str, &str, &str) =
        (30, 2033, "lm.strip.3", "Audio/Sink", "lm.strip.3");

    #[test]
    fn native_streams_without_an_application_name_use_the_node_name() {
        let m = model(&[(5, 105, "native-node", "Stream/Output/Audio", ""), BROWSER]);
        let rules = rules(&[("native-node", 3)]);
        let rows = list(&m, &rules);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].playing);
        assert_eq!(rows[0].name, "native-node");
        assert_eq!(
            pending_moves(&m, &rules, &[strip(3, StripKind::Virtual)], &HashMap::new()),
            [(5, 2033)]
        );
    }

    #[test]
    fn only_other_peoples_playback_streams_count_as_apps() {
        let m = model(&[
            stream(1, "Firefox"),
            (
                2,
                2,
                "lm.strip.3.out",
                "Stream/Output/Audio",
                "lm.strip.3.out",
            ),
            (3, 3, "recorder", "Stream/Input/Audio", "recorder"),
            BROWSER,
        ]);
        let apps: Vec<&NodeInfo> = m.nodes.values().filter(|n| is_app_stream(n)).collect();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].app, "Firefox");
    }

    #[test]
    fn lists_playing_and_remembered_apps_once_each() {
        let m = model(&[stream(1, "Firefox"), stream(2, "Firefox"), stream(3, "mpv")]);
        let got = list(&m, &rules(&[("Firefox", 3), ("vesktop", 4)]));
        assert_eq!(got.iter().map(|a| a.streams).collect::<Vec<_>>(), [2, 1, 0]);
        let want = [
            ("Firefox", Some(3), true),
            ("mpv", None, true),
            ("vesktop", Some(4), false),
        ];
        let got: Vec<_> = got
            .iter()
            .map(|a| (a.name.as_str(), a.strip, a.playing))
            .collect();
        assert_eq!(got, want);
    }

    #[test]
    fn route_status_counts_streams_and_checks_sink_identity() {
        let mut m = model(&[
            stream(1, "Chat"),
            stream(2, "Chat"),
            stream(3, "Chat"),
            stream(4, "Chat"),
            BROWSER,
            (31, 2034, "lm.strip.4", "Audio/Sink", "lm.strip.4"),
        ]);
        m.nodes.get_mut(&30).unwrap().description = "Same".into();
        m.nodes.get_mut(&31).unwrap().description = "Same".into();
        // Stereo on the chosen sink, another sink, both sinks, and no link.
        for (id, output_node, input_node) in
            [(1, 1, 30), (2, 1, 30), (3, 2, 31), (4, 3, 30), (5, 3, 31)]
        {
            m.links.insert(
                id,
                crate::registry::LinkInfo {
                    id,
                    output_node,
                    input_node,
                    output_port: id,
                    input_port: id + 10,
                },
            );
        }
        let rows = list(&m, &rules(&[("Chat", 3)]));
        assert_eq!(rows[0].targets, ["Same · node #30", "Same · node #31"]);
        assert_eq!((rows[0].streams, rows[0].on_strip), (4, 1));
    }

    /// Games launched once must not pile up: only apps the user chose a strip
    /// for stay listed after they close.
    #[test]
    fn closed_apps_stay_listed_only_if_a_strip_was_chosen() {
        let r = rules(&[("vesktop", 4)]);
        let running = model(&[stream(1, "vesktop"), stream(2, "some-game")]);
        assert_eq!(list(&running, &r).len(), 2);
        let left: Vec<String> = list(&GraphModel::default(), &r)
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(left, ["vesktop"]);
    }

    #[test]
    fn every_stream_of_a_remembered_app_is_pointed_at_its_strip() {
        let m = model(&[
            stream(1, "Firefox"),
            stream(2, "Firefox"),
            stream(3, "mpv"),
            BROWSER,
        ]);
        let mut got = pending_moves(
            &m,
            &rules(&[("Firefox", 3)]),
            &[strip(3, StripKind::Virtual)],
            &HashMap::new(),
        );
        got.sort();
        assert_eq!(got, [(1, 2033), (2, 2033)]);
    }

    #[test]
    fn a_stream_is_told_again_only_when_the_strip_was_recreated() {
        let m = model(&[stream(1, "Firefox"), BROWSER]);
        let r = rules(&[("Firefox", 3)]);
        let strips = [strip(3, StripKind::Virtual)];
        assert!(pending_moves(&m, &r, &strips, &HashMap::from([(1, 2033)])).is_empty());
        // Same strip, older serial: the mixer restarted underneath the app.
        assert_eq!(
            pending_moves(&m, &r, &strips, &HashMap::from([(1, 1999)])),
            [(1, 2033)]
        );
    }

    #[test]
    fn ignore_non_sinks_and_target_the_new_sink_during_a_rename() {
        let mut m = model(&[
            stream(1, "Firefox"),
            (32, 44, "lm.strip.3", "Audio/Source", "other"),
        ]);
        let r = rules(&[("Firefox", 3)]);
        let s = [strip(3, StripKind::Virtual)];
        assert!(pending_moves(&m, &r, &s, &HashMap::new()).is_empty());
        m.nodes
            .extend(model(&[BROWSER, (35, 3000, "lm.strip.3", "Audio/Sink", "new")]).nodes);
        assert_eq!(pending_moves(&m, &r, &s, &HashMap::new()), [(1, 3000)]);
    }

    #[test]
    fn nothing_moves_to_a_missing_or_hardware_strip() {
        let m = model(&[stream(1, "Firefox"), BROWSER]);
        let r = rules(&[("Firefox", 3)]);
        assert!(
            pending_moves(&m, &r, &[strip(3, StripKind::Hardware)], &HashMap::new()).is_empty()
        );
        let gone = model(&[stream(1, "Firefox")]);
        assert!(
            pending_moves(&gone, &r, &[strip(3, StripKind::Virtual)], &HashMap::new()).is_empty()
        );
    }
}

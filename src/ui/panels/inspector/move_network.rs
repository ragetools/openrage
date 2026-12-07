use or_io::mrf::{KeyIndex, MvCondition, MvNetworkDef, NodeBody, Test};

use super::*;

/// The network as a tree: each state machine, its states, each state's
/// transitions with their target and conditions, then the nodes by kind.
pub(super) fn draw_move_network(ui: &mut egui::Ui, state: &mut AppState, doc_id: DocumentId) {
    let state: &AppState = state;
    ui.heading(tr!("Move Network"));
    ui.separator();
    let network = match state.move_network(doc_id) {
        Ok(network) => network,
        Err(why) => {
            ui.colored_label(theme::WARNING, why);
            return;
        }
    };
    let name = |hash: u32| {
        (state.install.name_index.name_of(hash))
            .map_or_else(|| hash_text(hash, None), str::to_string)
    };
    let edges = network.edges();
    ui.label(tr!(
        "Nodes: {nodes}, requests: {requests}, flags: {flags}",
        nodes = network.nodes.len(),
        requests = network.requests.len(),
        flags = network.flags.len()
    ));

    let machines: Vec<usize> = (0..network.nodes.len())
        .filter(|&i| {
            matches!(
                network.nodes[i].body,
                NodeBody::StateMachine(_) | NodeBody::InlinedStateMachine(_)
            )
        })
        .collect();
    egui::CollapsingHeader::new(tr!("State machines ({count})", count = machines.len()))
        .id_salt("mrf_machines")
        .default_open(true)
        .show(ui, |ui| {
            for &m in &machines {
                let machine = &network.nodes[m];
                let ids: Vec<u32> = match &machine.body {
                    NodeBody::StateMachine(sm) => sm.states.iter().map(|s| s.id).collect(),
                    NodeBody::InlinedStateMachine(ism) => ism.states.iter().map(|s| s.id).collect(),
                    _ => continue,
                };
                egui::CollapsingHeader::new(tr_n!(
                    "{icon} {name} ({kind}, {count} state)",
                    "{icon} {name} ({kind}, {count} states)",
                    ids.len(),
                    icon = ph::TREE_STRUCTURE,
                    name = name(machine.id),
                    kind = machine.node_type.name()
                ))
                .id_salt(("mrf_machine", m))
                .show(ui, |ui| {
                    for (id, at) in ids.iter().zip(&edges[m].states) {
                        let initial = at.is_some() && *at == edges[m].initial;
                        let Some(s) = *at else {
                            ui.label(tr!("{name} (no node at its offset)", name = name(*id)));
                            continue;
                        };
                        let transitions = match &network.nodes[s].body {
                            NodeBody::StateMachine(sm) => &sm.transitions,
                            NodeBody::State(st) => &st.transitions,
                            _ => {
                                ui.label(name(*id));
                                continue;
                            }
                        };
                        let heading = if initial {
                            tr_n!(
                                "{name} — initial ({count} transition)",
                                "{name} — initial ({count} transitions)",
                                transitions.len(),
                                name = name(*id)
                            )
                        } else {
                            tr_n!(
                                "{name} ({count} transition)",
                                "{name} ({count} transitions)",
                                transitions.len(),
                                name = name(*id)
                            )
                        };
                        egui::CollapsingHeader::new(heading)
                            .id_salt(("mrf_state", m, s))
                            .show(ui, |ui| {
                                for (t, target) in transitions.iter().zip(&edges[s].transitions) {
                                    let target = target.map_or_else(
                                        || "?".to_string(),
                                        |n| name(network.nodes[n].id),
                                    );
                                    let duration = if t.duration_from_signal() {
                                        format!("{} s", name(t.signal))
                                    } else {
                                        format!("{} s", t.duration)
                                    };
                                    let modifier = t.modifier();
                                    let said = if t.conditions.is_empty() {
                                        tr!(
                                            "→ {target}, {duration} {modifier}, always",
                                            target = target,
                                            duration = duration,
                                            modifier = modifier
                                        )
                                    } else {
                                        tr!(
                                            "→ {target}, {duration} {modifier}, when {when}",
                                            target = target,
                                            duration = duration,
                                            modifier = modifier,
                                            when = (t.conditions.iter())
                                                .map(|c| condition(c, network, &name))
                                                .reduce(|a, b| tr!("{a} and {b}", a = a, b = b))
                                                .unwrap_or_default()
                                        )
                                    };
                                    ui.label(said);
                                }
                            });
                    }
                });
            }
        });

    egui::CollapsingHeader::new(tr!("Nodes by kind"))
        .id_salt("mrf_kinds")
        .show(ui, |ui| {
            for (kind, count) in network.node_counts() {
                egui::CollapsingHeader::new(format!("{} ({count})", kind.name()))
                    .id_salt(("mrf_kind", kind as u16))
                    .show(ui, |ui| {
                        for node in network.nodes.iter().filter(|n| n.node_type == kind) {
                            ui.monospace(name(node.id));
                        }
                    });
            }
        });
}

/// One condition in words, with the request or flag it tests named by its key.
fn condition(c: &MvCondition, network: &MvNetworkDef, name: &dyn Fn(u32) -> String) -> String {
    let bit = |list: &[KeyIndex], index: u32| {
        list.iter()
            .find(|k| k.index == index)
            .map_or_else(|| format!("#{index}"), |k| name(k.key))
    };
    match c.test {
        Test::InRange {
            signal,
            upper,
            lower,
        } => tr!(
            "{signal} in [{lower}, {upper}]",
            signal = name(signal),
            lower = lower,
            upper = upper
        ),
        Test::OutOfRange {
            signal,
            upper,
            lower,
        } => tr!(
            "{signal} outside [{lower}, {upper}]",
            signal = name(signal),
            lower = lower,
            upper = upper
        ),
        Test::OnRequest { request, not_set } => {
            let request = bit(&network.requests, request);
            match not_set {
                0 => tr!("request {request} set", request = request),
                _ => tr!("request {request} not set", request = request),
            }
        }
        Test::OnFlag { flag, not_set } => {
            let flag = bit(&network.flags, flag);
            match not_set {
                0 => tr!("flag {flag} set", flag = flag),
                _ => tr!("flag {flag} not set", flag = flag),
            }
        }
        Test::AtEvent { event, not_set } => match not_set {
            0 => tr!("event {event}", event = name(event)),
            _ => tr!("not event {event}", event = name(event)),
        },
        Test::GreaterThan { signal, value } => format!("{} > {value}", name(signal)),
        Test::GreaterThanEqual { signal, value } => format!("{} >= {value}", name(signal)),
        Test::LessThan { signal, value } => format!("{} < {value}", name(signal)),
        Test::LessThanEqual { signal, value } => format!("{} <= {value}", name(signal)),
        Test::LifetimeGreaterThan { lifetime } => {
            tr!("time in state > {seconds} s", seconds = lifetime)
        }
        Test::LifetimeLessThan { lifetime } => {
            tr!("time in state < {seconds} s", seconds = lifetime)
        }
        Test::OnMoveEventTag { tag, not_set } => match not_set {
            0 => tr!("tag {tag}", tag = name(tag)),
            _ => tr!("not tag {tag}", tag = name(tag)),
        },
        Test::BoolEquals { signal, value } => format!("{} == {}", name(signal), value != 0),
    }
}

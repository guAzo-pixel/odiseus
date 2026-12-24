//! Building the ordered list of operations for a package (spec: state-and-steps, R4).

use std::collections::{BTreeSet, HashMap};

use crate::adapters::{self, Operation};
use crate::package::Package;

/// The operations a package needs, in the order they run.
pub fn plan(package: &Package) -> Vec<&'static Operation> {
    let app_of: HashMap<&str, &str> = package
        .services
        .iter()
        .map(|s| (s.name.as_str(), s.app.as_str()))
        .collect();
    let mut apps: BTreeSet<&str> = app_of.values().copied().collect();
    apps.insert(adapters::HOST);

    // Every operation the package includes, in declaration order: adapters in the
    // order Odiseus declares them, each adapter's operations, then its connections.
    let mut included: Vec<&'static Operation> = Vec::new();
    for a in adapters::ADAPTERS.iter().filter(|a| apps.contains(a.app)) {
        included.extend(a.operations.iter());
        for c in a.connections {
            let wanted = package.connections.iter().any(|(f, t)| {
                app_of.get(f.as_str()) == Some(&a.app) && app_of.get(t.as_str()) == Some(&c.to_app)
            });
            if wanted {
                included.push(&c.operation);
            }
        }
    }
    let index: HashMap<&str, usize> = included
        .iter()
        .enumerate()
        .map(|(i, o)| (o.id, i))
        .collect();

    // Kahn's algorithm, always taking the earliest-declared ready operation.
    let deps: Vec<Vec<usize>> = included
        .iter()
        .map(|o| {
            o.depends_on
                .iter()
                .chain(o.after.iter())
                .filter_map(|d| index.get(d).copied())
                .collect()
        })
        .collect();
    let mut done = vec![false; included.len()];
    let mut order = Vec::with_capacity(included.len());
    while order.len() < included.len() {
        let next = (0..included.len())
            .find(|&i| !done[i] && deps[i].iter().all(|&d| done[d]))
            .expect("package check rejects cycles and missing dependencies");
        done[next] = true;
        order.push(included[next]);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multimedia() -> Package {
        crate::package::check(include_str!("../packages/multimedia/package.toml"))
            .expect("official package is valid")
    }

    fn position(plan: &[&Operation], id: &str) -> usize {
        plan.iter()
            .position(|o| o.id == id)
            .unwrap_or_else(|| panic!("{id} not in plan"))
    }

    #[test]
    fn plan_is_stable() {
        let a: Vec<_> = plan(&multimedia()).iter().map(|o| o.id).collect();
        let b: Vec<_> = plan(&multimedia()).iter().map(|o| o.id).collect();
        assert_eq!(a, b);
    }

    #[test]
    fn plan_respects_dependencies_and_after() {
        // All of them: what comes after a login names the ones of every package.
        let all = crate::package::OFFICIAL.map(|name| {
            let text = crate::package::official(name).unwrap();
            (crate::package::check(text).unwrap(), String::new())
        });
        let p = plan(&crate::installed::together(&all));
        for (i, o) in p.iter().enumerate() {
            for d in o.depends_on.iter().chain(o.after.iter()) {
                assert!(
                    position(&p, d) < i,
                    "{} runs before its dependency {d}",
                    o.id
                );
            }
        }
        let init = position(&p, "seerr.initialize");
        assert!(position(&p, "seerr.connect.sonarr") < init);
        assert!(position(&p, "seerr.connect.radarr") < init);
    }

    #[test]
    fn immich_waits_for_its_database_and_caddy_for_its_account() {
        let text = crate::package::official("photos").unwrap();
        let p = plan(&crate::package::check(text).unwrap());
        for (first, then) in [
            ("immich-db.ready", "immich.start"),
            ("immich-cache.ready", "immich.start"),
            ("immich-ml.ready", "immich.start"),
            ("immich.ready", "host.caddy_config"),
        ] {
            assert!(position(&p, first) < position(&p, then), "{first}");
        }
    }

    #[test]
    fn plan_has_every_operation_once() {
        let p = plan(&multimedia());
        let ids: BTreeSet<_> = p.iter().map(|o| o.id).collect();
        assert_eq!(ids.len(), p.len());
        assert!(ids.contains("prowlarr.application.sonarr"));
        assert!(ids.contains("seerr.libraries"));
    }
}

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// A single term parsed from the DIO OBO ontology (`dio.obo`).
#[derive(Debug, Clone)]
pub struct OntologyTerm {
    pub id: String,
    pub name: String,
    pub definition: String,
    pub parents: Vec<String>,
    pub children: Vec<String>,
}

/// Flattened, display-ready tree node for the ontology sidebar.
#[derive(Debug, Clone)]
pub struct CategoryNode {
    pub id: String,
    pub name: String,
    pub definition: String,
    pub depth: usize,
    pub image_count: usize,
    pub has_children: bool,
    pub children: Vec<CategoryNode>,
}

/// Parsed DIO ontology + DIAF container-to-term associations.
#[derive(Debug, Clone, Default)]
pub struct Ontology {
    pub terms: HashMap<String, OntologyTerm>,
    /// Map from DIO term ID -> sorted set of lowercase image names directly tagged with this term.
    pub term_images: HashMap<String, BTreeSet<String>>,
    /// Map from lowercase image name -> sorted set of DIO term IDs.
    pub image_terms: HashMap<String, BTreeSet<String>>,
}

impl Ontology {
    /// Parses `dio.obo` and `dio.diaf` text payloads into a complete ontology graph.
    pub fn parse(obo_text: &str, diaf_text: &str) -> Self {
        let mut terms: HashMap<String, OntologyTerm> = HashMap::new();
        let mut current: Option<OntologyTerm> = None;

        let commit_term = |current: &mut Option<OntologyTerm>,
                           terms: &mut HashMap<String, OntologyTerm>| {
            if let Some(term) = current.take()
                && !term.id.is_empty()
            {
                terms.insert(term.id.clone(), term);
            }
        };

        for raw_line in obo_text.lines() {
            let line = raw_line.trim();
            if line == "[Term]" {
                commit_term(&mut current, &mut terms);
                current = Some(OntologyTerm {
                    id: String::new(),
                    name: String::new(),
                    definition: String::new(),
                    parents: Vec::new(),
                    children: Vec::new(),
                });
            } else if line.starts_with('[') && line.ends_with(']') {
                // Other OBO stanza (e.g. [Typedef])
                commit_term(&mut current, &mut terms);
            } else if let Some(term) = current.as_mut() {
                if let Some(val) = line.strip_prefix("id:") {
                    term.id = val.trim().to_string();
                } else if let Some(val) = line.strip_prefix("name:") {
                    term.name = val.trim().to_string();
                } else if let Some(val) = line.strip_prefix("def:") {
                    term.definition = strip_obo_definition(val.trim());
                } else if let Some(val) = line.strip_prefix("is_a:") {
                    // Strip trailing OBO comments like `! Operation`
                    let parent_id = val
                        .split('!')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if !parent_id.is_empty() && !term.parents.contains(&parent_id) {
                        term.parents.push(parent_id);
                    }
                }
            }
        }
        commit_term(&mut current, &mut terms);

        // Link parents -> children deterministically.
        let parent_child_pairs: Vec<(String, String)> = terms
            .values()
            .flat_map(|t| {
                t.parents
                    .iter()
                    .map(move |p| (p.clone(), t.id.clone()))
            })
            .collect();

        for (parent_id, child_id) in parent_child_pairs {
            if let Some(parent) = terms.get_mut(&parent_id)
                && !parent.children.contains(&child_id)
            {
                parent.children.push(child_id);
            }
        }

        // Sort children alphabetically by term name for a clean UI tree.
        let names_by_id: HashMap<String, String> = terms
            .iter()
            .map(|(id, t)| (id.clone(), t.name.to_ascii_lowercase()))
            .collect();
        for term in terms.values_mut() {
            term.children.sort_by(|a, b| {
                let na = names_by_id.get(a).map(String::as_str).unwrap_or("");
                let nb = names_by_id.get(b).map(String::as_str).unwrap_or("");
                na.cmp(nb).then_with(|| a.cmp(b))
            });
        }

        // Parse DIAF (tab- or whitespace-separated `<DIO_ID> <image_name>`).
        let mut term_images: HashMap<String, BTreeSet<String>> = HashMap::new();
        let mut image_terms: HashMap<String, BTreeSet<String>> = HashMap::new();

        for line in diaf_text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            if let (Some(term_id), Some(image_name)) = (parts.next(), parts.next()) {
                let img = image_name.to_ascii_lowercase();
                term_images
                    .entry(term_id.to_string())
                    .or_default()
                    .insert(img.clone());
                image_terms
                    .entry(img)
                    .or_default()
                    .insert(term_id.to_string());
            }
        }

        Self {
            terms,
            term_images,
            image_terms,
        }
    }

    /// Returns all unique lowercase image names associated with `term_id` or any
    /// of its descendant terms (cycle-safe).
    pub fn images_for_term_recursive(&self, term_id: &str) -> BTreeSet<String> {
        let mut result = BTreeSet::new();
        let mut visited = HashSet::new();
        self.collect_images(term_id, &mut visited, &mut result);
        result
    }

    fn collect_images(
        &self,
        term_id: &str,
        visited: &mut HashSet<String>,
        out: &mut BTreeSet<String>,
    ) {
        if !visited.insert(term_id.to_string()) {
            return;
        }
        if let Some(direct) = self.term_images.get(term_id) {
            out.extend(direct.iter().cloned());
        }
        if let Some(term) = self.terms.get(term_id) {
            for child_id in &term.children {
                self.collect_images(child_id, visited, out);
            }
        }
    }

    /// Returns human-readable category names assigned directly to an image.
    pub fn categories_for_image(&self, image_name: &str) -> Vec<String> {
        let key = image_name.to_ascii_lowercase();
        let Some(ids) = self.image_terms.get(&key) else {
            return Vec::new();
        };
        let mut names: Vec<String> = ids
            .iter()
            .filter_map(|id| self.terms.get(id).map(|t| t.name.clone()))
            .filter(|n| !n.is_empty())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// Builds a clean, populated category tree containing only categories that
    /// have at least one matching image in `available_images` (pass `None` to
    /// include all categories with any DIAF entry).
    pub fn build_category_tree(
        &self,
        available_images: Option<&HashSet<String>>,
    ) -> Vec<CategoryNode> {
        let mut roots: Vec<&OntologyTerm> = self
            .terms
            .values()
            .filter(|t| t.parents.iter().all(|p| !self.terms.contains_key(p)))
            .collect();
        roots.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut nodes = Vec::new();
        for root in roots {
            let mut path = HashSet::new();
            if let Some(node) = self.build_node(&root.id, 0, available_images, &mut path) {
                nodes.push(node);
            }
        }

        // If the ontology has a single wrapper root (e.g. "Operation"), unwrap
        // its children so the sidebar starts with immediately useful categories.
        if nodes.len() == 1 && !nodes[0].children.is_empty() {
            let mut unwrapped = nodes.remove(0).children;
            decrement_depth(&mut unwrapped);
            return unwrapped;
        }
        nodes
    }

    fn build_node(
        &self,
        term_id: &str,
        depth: usize,
        available_images: Option<&HashSet<String>>,
        path: &mut HashSet<String>,
    ) -> Option<CategoryNode> {
        if !path.insert(term_id.to_string()) {
            return None;
        }
        let term = self.terms.get(term_id)?;

        let mut all_images = self.images_for_term_recursive(term_id);
        if let Some(avail) = available_images {
            all_images.retain(|img| avail.contains(img));
        }

        if all_images.is_empty() {
            path.remove(term_id);
            return None;
        }

        let mut children = Vec::new();
        for child_id in &term.children {
            if let Some(child_node) = self.build_node(child_id, depth + 1, available_images, path) {
                children.push(child_node);
            }
        }
        path.remove(term_id);

        Some(CategoryNode {
            id: term.id.clone(),
            name: term.name.clone(),
            definition: term.definition.clone(),
            depth,
            image_count: all_images.len(),
            has_children: !children.is_empty(),
            children,
        })
    }

    /// Returns a map of category name -> recursive count for top-level overview stats.
    pub fn top_level_counts(&self, available_images: Option<&HashSet<String>>) -> BTreeMap<String, usize> {
        self.build_category_tree(available_images)
            .into_iter()
            .map(|n| (n.name, n.image_count))
            .collect()
    }
}

fn decrement_depth(nodes: &mut [CategoryNode]) {
    for node in nodes {
        node.depth = node.depth.saturating_sub(1);
        decrement_depth(&mut node.children);
    }
}

fn strip_obo_definition(raw: &str) -> String {
    if let Some(after_first_quote) = raw.strip_prefix('"')
        && let Some(end_quote) = after_first_quote.rfind('"')
    {
        return after_first_quote[..end_quote].to_string();
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_OBO: &str = r#"
[Term]
id: DIO:0000001
name: Operation
def: "Root bioinformatics operation."

[Term]
id: DIO:0000231
name: Sequence editing
def: "Edit or change a molecular sequence."
is_a: DIO:0000001 ! Operation

[Term]
id: DIO:0000232
name: Sequence merging
def: "Merge overlapping sequences."
is_a: DIO:0000231

[Term]
id: DIO:0000233
name: Sequence conversion
def: "Convert formats."
is_a: DIO:0000231
is_a: DIO:0000001

[Term]
id: DIO:0000999
name: Unused category
def: "Has no images."
is_a: DIO:0000001
"#;

    const SAMPLE_DIAF: &str = r#"
DIO:0000232	flash
DIO:0000233	alter
DIO:0000233	bioconvert
"#;

    #[test]
    fn parses_multi_parent_terms_and_prunes_empty_categories() {
        let ont = Ontology::parse(SAMPLE_OBO, SAMPLE_DIAF);
        assert_eq!(ont.terms.len(), 5);
        assert_eq!(ont.terms["DIO:0000233"].parents.len(), 2);

        let editing_imgs = ont.images_for_term_recursive("DIO:0000231");
        assert!(editing_imgs.contains("flash"));
        assert!(editing_imgs.contains("alter"));
        assert!(editing_imgs.contains("bioconvert"));
        assert_eq!(editing_imgs.len(), 3);

        let tree = ont.build_category_tree(None);
        // Single root "Operation" is unwrapped; "Unused category" is pruned.
        assert!(!tree.iter().any(|n| n.id == "DIO:0000999"));
        assert!(tree.iter().any(|n| n.id == "DIO:0000231" && n.image_count == 3));
    }

    #[test]
    fn looks_up_categories_for_image() {
        let ont = Ontology::parse(SAMPLE_OBO, SAMPLE_DIAF);
        let cats = ont.categories_for_image("FLASH");
        assert_eq!(cats, vec!["Sequence merging".to_string()]);
    }
}

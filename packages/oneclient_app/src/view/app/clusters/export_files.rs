use freya::prelude::*;

use crate::components::{FileChoice, tree_file_picker};

#[derive(PartialEq)]
pub struct EmbeddedFiles {
    #[allow(dead_code)]
    cluster_id: i64,
    choice: FileChoice,
}

impl EmbeddedFiles {
    pub fn new(cluster_id: i64, choice: FileChoice) -> Self {
        Self { cluster_id, choice }
    }
}

impl Component for EmbeddedFiles {
    fn render(&self) -> impl IntoElement {
        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::flex(1.))
            .content(Content::Flex)
            .spacing(12.)
            .children(tree_file_picker(self.choice, true))
            .into_element()
    }
}

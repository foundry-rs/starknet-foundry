use camino::Utf8PathBuf;
use foundry_ui::styling::OutputBuilder;
use serde::Serialize;

use crate::response::cast_message::SncastCommandMessage;

#[derive(Serialize)]
pub struct GenerateInterfaceResponse {
    pub path: Utf8PathBuf,
}

impl SncastCommandMessage for GenerateInterfaceResponse {
    fn text(&self) -> String {
        OutputBuilder::new()
            .success_message("Cairo interface generated successfully")
            .field("Path", self.path.as_str())
            .build()
    }
}

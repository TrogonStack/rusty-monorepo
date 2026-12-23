use std::path::PathBuf;

use super::config_file::ConfigFile;
use super::error::SettingsError;
use super::location::GlobalConfigLocation;
use super::project_root::ProjectRoot;
use super::selection::ConfigSelection;
use super::skills_settings::SkillsSettings;
use super::warning::ConfigWarning;

/// The settings for one invocation, with the files they came from and the
/// mistakes found in them.
#[derive(Debug, Default)]
pub struct LoadedSettings {
    pub settings: SkillsSettings,
    pub local_source: Option<PathBuf>,
    pub global_source: Option<PathBuf>,
    pub warnings: Vec<ConfigWarning>,
}

impl LoadedSettings {
    /// Both files are optional. A global file named with `--config` or
    /// `TRG_CONFIG` is the exception: it must exist, as for every other command.
    pub fn load(
        selection: ConfigSelection,
        global: &GlobalConfigLocation,
        root: &ProjectRoot,
    ) -> Result<Self, SettingsError> {
        if selection.no_config {
            return Ok(Self::default());
        }
        let global_file = ConfigFile::global(global);
        if global.is_explicit() && !global_file.exists() {
            return Err(SettingsError::NotFound(global_file.path().to_path_buf()));
        }
        let local_file = ConfigFile::local(root);

        let mut warnings = Vec::new();
        let global_layer = global_file.read_layer()?;
        let local_layer = if local_file.is_same_file_as(&global_file) {
            None
        } else {
            local_file.read_layer()?
        };

        let mut loaded = Self::default();
        let mut take = |layer: Option<(_, Vec<ConfigWarning>)>, file: &ConfigFile| {
            layer.map(|(layer, found)| {
                warnings.extend(found);
                (layer, file.path().to_path_buf())
            })
        };
        let global_taken = take(global_layer, &global_file);
        let local_taken = take(local_layer, &local_file);
        loaded.global_source = global_taken.as_ref().map(|(_, path)| path.clone());
        loaded.local_source = local_taken.as_ref().map(|(_, path)| path.clone());
        loaded.settings = SkillsSettings::new(
            local_taken.map(|(layer, _)| layer),
            global_taken.map(|(layer, _)| layer),
        );
        loaded.warnings = warnings;
        Ok(loaded)
    }
}

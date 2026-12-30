use std::fs;
use std::path::PathBuf;

use crate::agentskills::settings::config_scope::ConfigScope;
use crate::agentskills::settings::error::SettingsError;
use crate::agentskills::settings::install_mode::InstallMode;
use crate::agentskills::settings::key::ConfigKey;
use crate::agentskills::settings::loaded_settings::LoadedSettings;
use crate::agentskills::settings::location::GlobalConfigLocation;
use crate::agentskills::settings::origin::Origin;
use crate::agentskills::settings::project_root::ProjectRoot;
use crate::agentskills::settings::selection::ConfigSelection;

struct World {
    _dir: tempfile::TempDir,
    root: ProjectRoot,
    global: PathBuf,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(dir.path()).unwrap();
    fs::create_dir_all(base.join("project/.config/trg")).unwrap();
    fs::create_dir_all(base.join("home")).unwrap();
    World {
        root: ProjectRoot::new(base.join("project")),
        global: base.join("home/config.toml"),
        _dir: dir,
    }
}

fn load(world: &World, selection: ConfigSelection) -> Result<LoadedSettings, SettingsError> {
    LoadedSettings::load(
        selection,
        &GlobalConfigLocation::Default(world.global.clone()),
        &world.root,
    )
}

#[test]
fn both_files_are_optional() {
    let world = world();
    let loaded = load(&world, ConfigSelection::default()).unwrap();
    assert_eq!(loaded.settings.mode(), InstallMode::Auto);
    assert!(loaded.local_source.is_none() && loaded.global_source.is_none());
    assert!(loaded.warnings.is_empty());
}

#[test]
fn the_project_file_overrides_the_global_one() {
    let world = world();
    fs::write(
        &world.global,
        "[skills]\nmode = \"symlink\"\nlockfile = false\n[mcp.servers.a]\nurl = \"u\"\n",
    )
    .unwrap();
    fs::write(world.root.config_file(), "[skills]\nmode = \"copy\"\n").unwrap();

    let loaded = load(&world, ConfigSelection::default()).unwrap();

    assert_eq!(loaded.settings.mode(), InstallMode::Copy);
    assert!(!loaded.settings.lockfile());
    assert_eq!(
        loaded.settings.origin(ConfigKey::Mode),
        Origin::File(ConfigScope::Local)
    );
    assert_eq!(
        loaded.settings.origin(ConfigKey::Lockfile),
        Origin::File(ConfigScope::Global)
    );
    assert_eq!(loaded.local_source, Some(world.root.config_file()));
    assert_eq!(loaded.global_source, Some(world.global.clone()));
}

#[test]
fn no_config_ignores_both_files_even_broken_ones() {
    let world = world();
    fs::write(&world.global, "not toml [").unwrap();
    fs::write(world.root.config_file(), "[mcp]\n").unwrap();

    let loaded = load(&world, ConfigSelection { no_config: true }).unwrap();

    assert!(loaded.local_source.is_none() && loaded.global_source.is_none());
    assert_eq!(loaded.settings.mode(), InstallMode::Auto);
}

#[test]
fn another_table_in_the_project_file_is_an_error_naming_file_and_table() {
    let world = world();
    fs::write(world.root.config_file(), "[secrets.backends.x]\nkind = \"keychain\"\n").unwrap();

    let error = load(&world, ConfigSelection::default()).unwrap_err();

    let text = error.to_string();
    assert!(text.contains(world.root.config_file().to_str().unwrap()), "{text}");
    assert!(text.contains("[secrets]"), "{text}");
}

#[test]
fn warnings_from_both_files_are_collected() {
    let world = world();
    fs::write(&world.global, "[skills]\nbogus = 1\n").unwrap();
    fs::write(world.root.config_file(), "[skills]\nscope = \"global\"\n").unwrap();

    let loaded = load(&world, ConfigSelection::default()).unwrap();

    let mut codes: Vec<&str> = loaded.warnings.iter().map(|w| w.code()).collect();
    codes.sort_unstable();
    assert_eq!(codes, ["SKILLS_CONFIG_LOCAL_KEY_IGNORED", "SKILLS_CONFIG_UNKNOWN_KEY"]);
}

#[test]
fn an_explicit_global_path_that_does_not_exist_is_an_error() {
    let world = world();
    let missing = world.global.clone();

    let error = LoadedSettings::load(
        ConfigSelection::default(),
        &GlobalConfigLocation::Explicit(missing),
        &world.root,
    )
    .unwrap_err();

    assert!(matches!(error, SettingsError::NotFound(_)), "{error:?}");
}

#[test]
fn a_project_file_that_is_the_global_file_is_read_once() {
    let world = world();
    let project_file = world.root.config_file();
    fs::write(&project_file, "[skills]\nscope = \"global\"\n").unwrap();

    let loaded = LoadedSettings::load(
        ConfigSelection::default(),
        &GlobalConfigLocation::Explicit(project_file.clone()),
        &world.root,
    )
    .unwrap();

    assert!(loaded.local_source.is_none());
    assert_eq!(loaded.global_source, Some(project_file));
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
}

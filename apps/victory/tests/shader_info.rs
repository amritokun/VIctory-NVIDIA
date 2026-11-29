use std::fs;
use std::process::Command;

fn shader_info() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_victory"));
    command.arg("shader-info").env_remove("VICTORY_SHADER_ONLY").env_remove("VICTORY_SHADER_SAVE").env_remove("VICTORY_LOG_FILE");
    command
}

fn container() -> Vec<u8> {
    // A synthetic DXBC header with no parts or game data.
    let mut bytes = vec![0; 32];
    bytes[..4].copy_from_slice(b"DXBC");
    bytes[20] = 1;
    bytes[24] = 32;
    bytes
}

#[test]
fn shader_info_names_a_missing_input_even_when_another_is_readable() {
    let tmp = tempfile::tempdir().unwrap();
    let valid = tmp.path().join("readable.txt");
    let missing = tmp.path().join("missing-shader-input");
    fs::write(&valid, "no shaders here").unwrap();

    let output = shader_info().arg(&valid).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("0 (in 0 files)"));

    let output = shader_info().args([&valid, &missing]).output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("missing-shader-input"));
}

#[test]
fn shader_info_saves_to_an_outside_directory_without_a_filter() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("input.bin");
    let save = tmp.path().join("dumps");
    let bytes = container();
    let hash = blake3::hash(&bytes).to_hex();
    fs::write(&input, &bytes).unwrap();

    for filter in [None, Some(&hash[..16])] {
        let mut command = shader_info();
        command.arg(&input).env("VICTORY_SHADER_SAVE", &save);
        if let Some(filter) = filter {
            command.env("VICTORY_SHADER_ONLY", filter);
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let saved = save.join(format!("{}.bin", &hash[..16]));
        assert_eq!(fs::read(&saved).unwrap(), bytes);
        fs::remove_file(saved).unwrap();
    }
}

#[test]
fn shader_info_replaces_an_existing_dump_without_leaving_staging_files() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("input.bin");
    let save = tmp.path().join("dumps");
    let bytes = container();
    let hash = blake3::hash(&bytes).to_hex();
    let saved = save.join(format!("{}.bin", &hash[..16]));
    fs::write(&input, &bytes).unwrap();

    let dump = || shader_info().arg(&input).env("VICTORY_SHADER_SAVE", &save).output().unwrap();
    let output = dump();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read(&saved).unwrap(), bytes);

    let previous_bytes = b"previous dump";
    fs::write(&saved, previous_bytes).unwrap();
    #[cfg(unix)]
    let mut previous = fs::File::open(&saved).unwrap();

    let output = dump();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read(&saved).unwrap(), bytes);
    let outputs: Vec<_> = fs::read_dir(&save).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(outputs, [saved]);

    #[cfg(unix)]
    {
        use std::io::Read;
        // A reader already holding the old file should not see it rewritten.
        let mut read = Vec::new();
        previous.read_to_end(&mut read).unwrap();
        assert_eq!(read, previous_bytes);
    }
}

#[test]
fn shader_info_refuses_to_create_an_output_folder_inside_a_checkout() {
    let tmp = tempfile::tempdir().unwrap();
    let checkout = tmp.path().join("checkout");
    fs::create_dir(&checkout).unwrap();
    fs::write(checkout.join(".victory-root"), []).unwrap();
    let input = tmp.path().join("input.bin");
    let save = checkout.join("dumps");
    let bytes = container();
    let hash = blake3::hash(&bytes).to_hex();
    fs::write(&input, &bytes).unwrap();

    let output = shader_info().arg(&input).env("VICTORY_SHADER_SAVE", &save)
        .env("VICTORY_SHADER_ONLY", &hash[..16]).output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("inside the VIctory source tree"));
    assert!(!save.exists());
}

#[test]
fn shader_info_does_not_save_shaders_excluded_by_the_filter() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("input.bin");
    let save = tmp.path().join("dumps");
    fs::write(&input, container()).unwrap();

    let output = shader_info().arg(&input).env("VICTORY_SHADER_SAVE", &save)
        .env("VICTORY_SHADER_ONLY", "0000000000000000").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(!save.exists());
}

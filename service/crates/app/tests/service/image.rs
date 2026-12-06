//! The service's image: what its build may read from the repository.

use riffle_service_testing::service_root;

/// The top-level folders of the repository that hold a crate of the Cargo workspace.
fn workspace_folders() -> Vec<String> {
    let manifest = std::fs::read_to_string(service_root().join("../Cargo.toml"))
        .expect("the workspace has a manifest");
    let members = manifest
        .split("members = [")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .unwrap_or_default();
    let mut folders: Vec<String> = members
        .split(',')
        .filter_map(|member| member.trim().trim_matches('"').split('/').next())
        .filter(|folder| !folder.is_empty())
        .map(str::to_owned)
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

#[test]
fn the_image_is_built_from_every_folder_the_workspace_names() {
    let dockerfile = std::fs::read_to_string(service_root().join("Dockerfile")).unwrap();
    let ignored = std::fs::read_to_string(service_root().join("Dockerfile.dockerignore")).unwrap();
    let folders = workspace_folders();
    assert!(folders.contains(&"service".to_owned()), "{folders:?}");
    for folder in folders {
        assert!(
            dockerfile.contains(&format!("\nCOPY {folder} {folder}\n")),
            "service/Dockerfile does not copy {folder}"
        );
        assert!(
            ignored.contains(&format!("\n!{folder}\n")),
            "service/Dockerfile.dockerignore leaves {folder} out"
        );
    }
}

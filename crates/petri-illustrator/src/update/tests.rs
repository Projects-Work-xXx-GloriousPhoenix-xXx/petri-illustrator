//! Tests of [`super`].

use std::io::Write;

use super::*;

#[test]
fn only_a_higher_number_is_newer() {
    for (version, than, is) in [
        ("1.4.1", "1.4.0", true),
        ("v1.10.0", "1.9.9", true),
        ("2.0.0", "1.99.99", true),
        ("1.4.0", "1.4.0", false),
        ("1.3.9", "1.4.0", false),
        ("1.5.0-beta", "1.4.0", false),
        ("nightly", "1.4.0", false),
    ] {
        assert_eq!(newer(version, than), is, "{version} than {than}");
    }
}

#[test]
fn the_answer_of_github_is_read() {
    let name = PACKAGE.map_or("none", |(name, _)| name);
    let text = format!(
        r#"{{"tag_name": "v9.0.1", "draft": false, "body": null, "assets": [
            {{"name": "SHA256SUMS.txt", "browser_download_url": "a", "size": 3, "digest": null}},
            {{"name": "{name}", "browser_download_url": "b", "size": 5, "digest": "sha256:00"}}]}}"#
    );
    let release: Release = serde_json::from_str(&text).unwrap();
    assert_eq!(release.version(), "9.0.1");
    let package = release
        .package()
        .map(|a| (a.browser_download_url.as_str(), a.size));
    assert_eq!(package, PACKAGE.map(|_| ("b", 5)));
}

#[test]
fn a_changed_file_is_refused() {
    let sum = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert!(is_whole(b"abc", Some(sum)));
    assert!(!is_whole(b"abd", Some(sum)));
    assert!(!is_whole(b"abc", None));
}

fn zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    let two = |n: usize| u16::try_from(n).unwrap().to_le_bytes();
    let four = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
    for &(name, bytes, pack) in files {
        let mut packer =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        packer.write_all(bytes).unwrap();
        let packed = if pack {
            packer.finish().unwrap()
        } else {
            bytes.to_vec()
        };
        let start = out.len();
        let sizes = [
            &two(if pack { 8 } else { 0 })[..],
            &[0; 8],
            &four(packed.len()),
            &four(bytes.len()),
            &two(name.len()),
        ]
        .concat();
        out.extend(
            [
                &b"PK\x03\x04\x14\0\0\0"[..],
                &sizes,
                &two(3),
                name.as_bytes(),
                b"xyz",
                &packed,
            ]
            .concat(),
        );
        list.extend(
            [
                &b"PK\x01\x02\x14\0\x14\0\0\0"[..],
                &sizes,
                &[0; 12],
                &four(start),
                name.as_bytes(),
            ]
            .concat(),
        );
    }
    let count = two(files.len());
    let start = out.len();
    out.extend_from_slice(&list);
    out.extend(
        [
            &b"PK\x05\x06\0\0\0\0"[..],
            &count,
            &count,
            &four(list.len()),
            &four(start),
            &[0; 2],
        ]
        .concat(),
    );
    out
}

#[test]
fn a_file_is_taken_out_of_an_archive() {
    let long = vec![7; 100_000];
    let archive = zip(&[
        ("a/LICENSE", b"text", false),
        ("a/program.exe", &long, true),
    ]);
    assert_eq!(archive::from_zip(&archive, "a/program.exe").unwrap(), long);
    assert_eq!(archive::from_zip(&archive, "a/LICENSE").unwrap(), b"text");
    assert_eq!(archive::from_zip(&archive, "program.exe"), None);
    assert_eq!(
        archive::from_zip(&archive[..archive.len() / 2], "a/LICENSE"),
        None
    );

    let mut tar = Vec::new();
    for (name, bytes) in [("./a/LICENSE", &b"text"[..]), ("a/program", &long)] {
        let mut head = [0_u8; 512];
        head[..name.len()].copy_from_slice(name.as_bytes());
        head[124..135].copy_from_slice(format!("{:011o}", bytes.len()).as_bytes());
        tar.extend(head);
        tar.extend_from_slice(bytes);
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.extend([0; 1024]);
    let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    packer.write_all(&tar).unwrap();
    let archive = packer.finish().unwrap();
    assert_eq!(archive::from_tar_gz(&archive, "a/program").unwrap(), long);
    assert_eq!(
        archive::from_tar_gz(&archive, "a/LICENSE").unwrap(),
        b"text"
    );
    assert_eq!(archive::from_tar_gz(&archive, "program"), None);
}

#[test]
fn the_new_program_takes_the_place_of_the_old_one() {
    let folder = std::env::temp_dir().join(format!("petri-update-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let own = folder.join("program 1.4.0.exe");
    std::fs::write(&own, "old").unwrap();
    put_in_place(b"new", &own).unwrap();
    assert_eq!(std::fs::read(&own).unwrap(), b"new");
    assert_eq!(
        std::fs::read(old_names(&own).next().unwrap()).unwrap(),
        b"old"
    );
    put_in_place(b"newer", &own).unwrap();
    assert_eq!(std::fs::read(&own).unwrap(), b"newer");
    remove_old(&own);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// From a server of its own, as from GitHub: what is the latest, the archive, the program in it.
#[test]
fn a_release_is_downloaded() {
    let Some((name, path)) = PACKAGE.filter(|(name, _)| name.ends_with(".zip")) else {
        return;
    };
    let archive = zip(&[(path, b"the program", true)]);
    let sum = ring::digest::digest(&ring::digest::SHA256, &archive);
    let sum: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let address = format!("http://{}", server.server_addr().to_ip().unwrap());
    let size = archive.len();
    let answer = format!(
        r#"{{"tag_name": "v9.0.0", "assets": [{{"name": "{name}", "size": {size},
            "browser_download_url": "{address}/file", "digest": "sha256:{sum}"}}]}}"#
    );
    let serving = std::thread::spawn(move || {
        for body in [answer.into_bytes(), archive] {
            let request = server.recv().unwrap();
            request
                .respond(tiny_http::Response::from_data(body))
                .unwrap();
        }
    });
    let release = latest(&address).unwrap();
    assert!(newer(release.version(), env!("CARGO_PKG_VERSION")));
    let here = AtomicU64::new(0);
    let got = download(release.package().unwrap(), &here).unwrap();
    assert_eq!(here.load(Ordering::Relaxed), size as u64);
    assert_eq!(unpack(&got).unwrap(), b"the program");
    serving.join().unwrap();
}

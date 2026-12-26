//! Packages as other programs leave them, made from one Kition wrote.
#![allow(dead_code)]

use std::io::{Cursor, Read, Write};

/// A package's parts, by name, in order.
pub type Parts = Vec<(String, Vec<u8>)>;

pub fn parts(bytes: &[u8]) -> Parts {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            (entry.name().to_string(), data)
        })
        .collect()
}

pub fn text(bytes: &[u8], name: &str) -> String {
    let part = parts(bytes).into_iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}"));
    String::from_utf8(part.1).unwrap()
}

fn zip_of(parts: &Parts, method: zip::CompressionMethod) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        out.start_file(name.as_str(), zip::write::SimpleFileOptions::default().compression_method(method)).unwrap();
        out.write_all(data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// `bytes` with its parts changed by `edit`.
pub fn repack(bytes: &[u8], edit: impl Fn(&mut Parts)) -> Vec<u8> {
    let mut parts = parts(bytes);
    edit(&mut parts);
    zip_of(&parts, zip::CompressionMethod::Deflated)
}

/// `bytes` with every part stored as it is, so that a part's bytes are found in the file.
pub fn stored(bytes: &[u8]) -> Vec<u8> {
    zip_of(&parts(bytes), zip::CompressionMethod::Stored)
}

/// Where the bytes of part `name` begin in the package `bytes`.
pub fn data_at(bytes: &[u8], name: &str) -> usize {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let entry = zip.by_name(name).unwrap();
    usize::try_from(entry.data_start()).unwrap()
}

/// Has the package say that part `name` is packed by `method`, in its header and in the directory.
pub fn set_method(bytes: &mut [u8], name: &str, method: u16) {
    for (mark, at_method, at_name) in [(b"PK\x03\x04", 8, 30), (b"PK\x01\x02", 10, 46)] {
        let at = (0..bytes.len() - 4).find(|&i| bytes[i..].starts_with(mark) && bytes[i + at_name..].starts_with(name.as_bytes())).unwrap();
        bytes[at + at_method..at + at_method + 2].copy_from_slice(&method.to_le_bytes());
    }
}

/// A picture of its own for each `n`.
pub fn png(n: u8) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(2, 2, image::Rgb([n; 3])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

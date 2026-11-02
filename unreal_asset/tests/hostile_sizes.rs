//! Sizes and counts read from a crafted file must fail cleanly, before anything is allocated
//! or looped over.

use std::io::Cursor;

use byteorder::{WriteBytesExt, LE};

use unreal_asset::asset::name_map::NameMap;
use unreal_asset::containers::chain::Chain;
use unreal_asset::engine_version::EngineVersion;
use unreal_asset::object_version::{ObjectVersion, ObjectVersionUE5};
use unreal_asset::properties::array_property::ArrayProperty;
use unreal_asset::reader::{
    archive_reader::ArchiveReader, archive_trait::ArchiveTrait, raw_reader::RawReader,
};
use unreal_asset::types::{fname::FName, PackageIndex};
use unreal_asset::unversioned::ancestry::Ancestry;
use unreal_asset::Asset;

fn reader(data: Vec<u8>) -> RawReader<Cursor<Vec<u8>>> {
    RawReader::new(
        Chain::new(Cursor::new(data), None),
        ObjectVersion::VER_UE4_FIXED_DEFAULT_ORIENTATION_OF_WIDGET_COMPONENT,
        ObjectVersionUE5::UNKNOWN,
        false,
        NameMap::new(),
    )
}

#[test]
fn read_bytes_refuses_lengths_the_archive_does_not_hold() {
    let mut reader = reader(vec![1, 2, 3, 4]);
    for length in [-1, i64::MIN, 5, i64::MAX] {
        assert!(reader.read_bytes(length).is_err(), "{length}");
    }
    assert_eq!(reader.read_bytes(3).unwrap(), [1, 2, 3]);
    assert!(reader.read_bytes(2).is_err());
    assert_eq!(reader.read_bytes(1).unwrap(), [4]);
    assert_eq!(reader.read_bytes(0).unwrap(), [] as [u8; 0]);
}

#[test]
fn check_element_count_compares_against_the_bytes_left() {
    let mut reader = reader(vec![0; 4]);
    for count in [0, 1, 4] {
        assert!(reader.check_element_count(count).is_ok(), "{count}");
    }
    for count in [-1, i32::MIN, 5, i32::MAX] {
        assert!(reader.check_element_count(count).is_err(), "{count}");
    }
}

#[test]
fn read_array_refuses_a_count_past_the_end_before_reading() {
    let mut reader = reader(vec![0; 4]);
    let array = reader.read_array_with_length(i32::MAX, |_| Ok(()));
    assert!(array.is_err());
}

/// The elements of this array read no bytes (`length / num_entries` is 0), so nothing but the
/// count check stops it from creating `i32::MAX` properties.
#[test]
fn array_of_zero_sized_elements_fails_instead_of_filling_memory() {
    let mut data = Vec::new();
    data.write_i32::<LE>(i32::MAX).unwrap();
    let result = ArrayProperty::new_no_header(
        &mut reader(data),
        FName::new_dummy("Array".to_string(), 0),
        Ancestry::default(),
        false,
        0,
        0,
        false,
        Some(FName::new_dummy("NotARealProperty".to_string(), 0)),
        None,
    );
    assert!(result.is_err());
}

#[test]
fn get_import_refuses_the_index_one_past_the_last_import() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/assets/duplicate_name_map_entries/"
    );
    let asset = Asset::new(
        Cursor::new(std::fs::read(format!("{dir}BIOME_AzureWeald.uasset")).unwrap()),
        Some(Cursor::new(
            std::fs::read(format!("{dir}BIOME_AzureWeald.uexp")).unwrap(),
        )),
        EngineVersion::VER_UE4_25,
    )
    .unwrap();

    // Import `n` is stored as the package index `-(n + 1)`.
    let count = asset.imports.len() as i32;
    assert!(asset.get_import(PackageIndex::new(-count)).is_some());
    assert!(asset.get_import(PackageIndex::new(-count - 1)).is_none());
}

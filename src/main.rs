mod challenges;

use std::{
    env,
    fs::{self, OpenOptions},
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{anyhow, ensure, Context, Result};
use sha2::{Digest, Sha256};
use vicerpf_core::{
    crypto::ctr_stripes,
    exe::{Exe, MAGIC_ENC},
    names::Names,
    rpf::{Archive, Entry, Source},
    verify,
};

const TITLE_SHA: &str = "e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993";
const ARCHIVE_SHA: &str = "fb30232fd94ccfdb2b85bb8deae860b7c449348f2b4a8c38d9395de1ad00b8fb";
const SCRIPT_SHA: &str = "ff0a66f1fed12808290be5e3cc0573a7bd8f15f9083ed73a47a3a892e3ad7676";
const PAYOUT_PATCH_SHA: &str = "e9ea17a92d069204908b0e5219e6aeb4c39a3f0353a747955e54cfb92c35cba2";
const FULL_PATCH_SHA: &str = "6f82fe386ae07e3c2da874d0b3283da363a7dcfa81c44ec9696f42fe135e8af7";
const NESTED_ARCHIVE: u64 = 0x6f50e302767e8a04;
const SCRIPT_ENTRY: u64 = 0x7ccf416188a4bc1f;
const SCRIPT_HASH: u32 = 0x9edaab12;
const CODE_START: usize = 0x180;

// Encoded VM operands. Each listed offset is the start of a push instruction
// in the shared finish handler. The opcode and instruction width stay intact.
const PUSH: [u8; 2] = [0xf6, 0xc2];
const FIRST: [u8; 4] = [0x90, 0x0f, 0x7e, 0xb7];
const SECOND: [u8; 4] = [0x7a, 0x5a, 0x14, 0x72];
const THIRD: [u8; 4] = [0x91, 0x1e, 0x2f, 0xbd];
const FINISHED: [u8; 4] = [0x93, 0xe7, 0xd4, 0x51];
const COMPLETED: [(usize, [u8; 4]); 6] = [
    (0x110117, SECOND),
    (0x110122, THIRD),
    (0x11019e, FINISHED),
    (0x110273, SECOND),
    (0x11027e, THIRD),
    (0x110289, FINISHED),
];

struct ArchiveBytes(Vec<u8>);

impl Source for ArchiveBytes {
    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let start = usize::try_from(offset)?;
        let end = start.checked_add(len).context("archive range overflow")?;
        Ok(self.0.get(start..end).context("archive range out of bounds")?.to_vec())
    }
}

fn verify_hash(bytes: &[u8], expected: &str, name: &str) -> Result<()> {
    let actual = format!("{:x}", Sha256::digest(bytes));
    ensure!(actual == expected, "Unsupported {name} SHA-256: {actual}");
    Ok(())
}

fn verify_archive(exe: &Exe, archive: &Archive) -> Result<()> {
    let (errors, notes) = verify::archive(exe, &Names::default(), archive, None);
    ensure!(
        errors.is_empty() && notes.is_empty(),
        "Archive verification failed: {} {:?} {:?}",
        archive.label,
        errors,
        notes
    );
    Ok(())
}

fn nested_archive(exe: &Exe, outer: &Archive) -> Result<Archive> {
    let entry = outer.entries.iter().find(|e| e.name == NESTED_ARCHIVE)
        .context("Missing nested story archive")?;
    outer.nested(exe, entry, "script_story000_master.rpf")
}

fn race_entry(archive: &Archive) -> Result<&Entry> {
    archive.entries.iter().find(|e| e.name == SCRIPT_ENTRY && e.hash32 == Some(SCRIPT_HASH))
        .context("Missing shared race script")
}

fn patch_script(mut body: Vec<u8>, payout_only: bool) -> Result<Vec<u8>> {
    verify_hash(&body, SCRIPT_SHA, "race script")?;
    for (offset, old) in COMPLETED {
        let start = CODE_START + offset;
        ensure!(body[start..start + 2] == PUSH && body[start + 2..start + 6] == old,
            "Unexpected finish instruction at code offset {offset:#x}");
        body[start + 2..start + 6].copy_from_slice(&FIRST);
    }
    verify_hash(&body, PAYOUT_PATCH_SHA, "payout patch")?;
    if !payout_only {
        challenges::apply(&mut body[CODE_START..]);
        verify_hash(&body, FULL_PATCH_SHA, "payout and challenges patch")?;
    }
    Ok(body)
}

fn fitted_zlib(body: &[u8], stored: usize) -> Result<Vec<u8>> {
    let mut options = zopfli::Options::default();
    options.iteration_count = 5.try_into()?;
    let mut compressed = Vec::new();
    zopfli::compress(options, zopfli::Format::Zlib, Cursor::new(body), &mut compressed)?;
    let gap = stored.checked_sub(compressed.len()).context("Patched stream does not fit")?;
    // Empty non-final DEFLATE blocks preserve the decoded bytes and their
    // checksum. A fixed-Huffman block followed by a stored block adds six
    // bytes and ends on a byte boundary. A stored block alone adds five.
    let alignment: &[u8] = match gap % 5 {
        0 => &[],
        1 => &[0x02, 0x00, 0x00, 0x00, 0xff, 0xff],
        _ => return Err(anyhow!("Patched stream cannot reach the original length")),
    };
    let remaining = gap
        .checked_sub(alignment.len())
        .context("Not enough space to align the patched stream")?;

    let mut output = Vec::with_capacity(stored);
    output.extend_from_slice(&compressed[..2]);
    output.extend_from_slice(alignment);
    for _ in 0..remaining / 5 {
        output.extend_from_slice(&[0x00, 0x00, 0x00, 0xff, 0xff]);
    }
    output.extend_from_slice(&compressed[2..]);
    Ok(output)
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1).peekable();
    let payout_only = args.next_if(|arg| arg == "--payout-only").is_some();
    let game = args.next().map(PathBuf::from);
    let output = args.next().map(PathBuf::from);
    let (Some(game), Some(output), None) = (game, output, args.next()) else {
        return Err(anyhow!("Usage: vodka-race-first-patch [--payout-only] <game directory> <new output .rpf>"));
    };
    ensure!(!output.exists(), "Output already exists: {}", output.display());

    let title = game.join("game_scarlett_master.exe");
    let archive_path = game.join("pack/story000/story000_script.rpf");
    verify_hash(&fs::read(&title)?, TITLE_SHA, "title executable")?;
    let mut archive_bytes = fs::read(&archive_path)?;
    verify_hash(&archive_bytes, ARCHIVE_SHA, "story script archive")?;

    let exe = Exe::load(&title)?;
    let outer = Archive::open(&exe, &archive_path)?;
    let inner = nested_archive(&exe, &outer)?;
    verify_archive(&exe, &outer)?;
    verify_archive(&exe, &inner)?;
    let entry = race_entry(&inner)?;
    let [chunk] = entry.chunks.as_slice() else { return Err(anyhow!("Unexpected race script chunk count")); };
    ensure!((chunk.codec, chunk.stored, chunk.pad, chunk.size) == (3, 880_363, 5, 2_949_120),
        "Unexpected race script chunk layout");
    let patched = patch_script(inner.read(&exe, entry)?, payout_only)?;
    let zlib = fitted_zlib(&patched, chunk.stored as usize)?;

    let mut raw = inner.read_raw(entry)?;
    let prefix = raw.len().checked_sub((chunk.stored + chunk.pad) as usize).context("Truncated race script chunk")?;
    ensure!(prefix == 16, "Unexpected race script prefix");
    let cipher = entry.cipher.as_ref().context("Missing race script cipher descriptor")?;
    let key = exe.key(cipher.key, MAGIC_ENC)?;
    ctr_stripes(exe.enc(), key, &cipher.iv, &mut raw[prefix..], cipher.stripes);
    raw[prefix..prefix + zlib.len()].copy_from_slice(&zlib);
    ctr_stripes(exe.enc(), key, &cipher.iv, &mut raw[prefix..], cipher.stripes);
    let start = usize::try_from(inner.base + entry.offset)? + prefix;
    archive_bytes[start..start + zlib.len()].copy_from_slice(&raw[prefix..prefix + zlib.len()]);

    // Verify output in memory before creating any file.
    let length = archive_bytes.len() as u64;
    let output_bytes = Arc::new(ArchiveBytes(archive_bytes));
    let result = Archive::open_source(&exe, output_bytes.clone(), Path::new(&output), 0, length,
        "patched story000_script.rpf".to_owned())?;
    let result_inner = nested_archive(&exe, &result)?;
    verify_archive(&exe, &result)?;
    verify_archive(&exe, &result_inner)?;
    ensure!(result_inner.read(&exe, race_entry(&result_inner)?)? == patched, "Patched archive round trip failed");
    OpenOptions::new().write(true).create_new(true).open(&output)?.write_all(&output_bytes.0)?;
    println!("Verified output: {}", output.display());
    Ok(())
}

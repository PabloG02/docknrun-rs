use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;

use crate::error::{DocknrunError, Result};

const USER_AGENT: &str = "docknrun-rs/0.1";

#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub destination: PathBuf,
    pub extracted_files: usize,
    pub bytes_downloaded: u64,
}

/// Downloads a test data archive or file from `url` into `dest_dir`.
/// If the downloaded file is a `.zip` archive, it is safely extracted (with
/// path-traversal protection) and the temporary archive is removed.
pub async fn download_and_extract(url: &str, dest_dir: &Path) -> Result<DownloadOutcome> {
    fs::create_dir_all(dest_dir)?;

    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()?;

    let response = client.get(url).send().await?.error_for_status()?;
    let filename = infer_filename(url);
    let is_zip = filename.to_ascii_lowercase().ends_with(".zip");

    let target_file = if is_zip {
        dest_dir.join(format!(".docknrun_tmp_{filename}"))
    } else {
        dest_dir.join(&filename)
    };

    let mut file = File::create(&target_file)?;
    let mut stream = response.bytes_stream();
    let mut bytes_downloaded: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        file.write_all(&chunk)?;
        bytes_downloaded += chunk.len() as u64;
    }
    file.flush()?;
    drop(file);

    if is_zip {
        let dest = dest_dir.to_path_buf();
        let archive_path = target_file.clone();
        let extracted = tokio::task::spawn_blocking(move || extract_zip_safe(&archive_path, &dest))
            .await
            .map_err(|e| DocknrunError::Other(e.to_string()))??;
        let _ = fs::remove_file(&target_file);
        Ok(DownloadOutcome {
            destination: dest_dir.to_path_buf(),
            extracted_files: extracted,
            bytes_downloaded,
        })
    } else {
        Ok(DownloadOutcome {
            destination: target_file,
            extracted_files: 1,
            bytes_downloaded,
        })
    }
}

fn infer_filename(url: &str) -> String {
    let without_query = url.split('?').next().unwrap_or(url);
    let candidate = without_query.rsplit('/').next().unwrap_or("");
    if candidate.is_empty() {
        "downloaded_data.bin".to_string()
    } else {
        candidate.to_string()
    }
}

/// Extracts a ZIP archive into `dest_dir`, skipping any unsafe entries that
/// attempt directory traversal outside `dest_dir`.
pub fn extract_zip_safe(archive_path: &Path, dest_dir: &Path) -> Result<usize> {
    let file = File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut count = 0usize;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(enclosed) = entry.enclosed_name().map(PathBuf::from) else {
            continue;
        };
        let out_path = dest_dir.join(enclosed);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut outfile = File::create(&out_path)?;
            io::copy(&mut entry, &mut outfile)?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    #[test]
    fn safely_extracts_zip_and_rejects_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("sample.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(f);
            writer
                .start_file("reads/sample.fasta", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b">seq1\nACGT\n").unwrap();
            writer
                .start_file("../escape.txt", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"evil").unwrap();
            writer.finish().unwrap();
        }

        let out_dir = tmp.path().join("out");
        fs::create_dir_all(&out_dir).unwrap();
        let count = extract_zip_safe(&zip_path, &out_dir).unwrap();
        assert_eq!(count, 1);
        assert!(out_dir.join("reads/sample.fasta").exists());
        assert!(!tmp.path().join("escape.txt").exists());
    }
}

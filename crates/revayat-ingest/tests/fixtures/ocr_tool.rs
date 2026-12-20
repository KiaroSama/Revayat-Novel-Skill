use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    match std::env::args().nth(4).as_deref() {
        Some("eng") => stdout.write_all(concat!(
            "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n",
            "1\t1\t0\t0\t0\t0\t0\t0\t10\t10\t-1\t\n",
            "5\t1\t1\t1\t1\t1\t1\t2\t3\t4\t97.5\tTest\n",
        ).as_bytes()),
        Some("malformed") => stdout.write_all(&[0xff]),
        Some("oversized") => {
            let block = [b'x'; 64 * 1024];
            for _ in 0..272 {
                stdout.write_all(&block)?;
            }
            Ok(())
        }
        Some("stalled") => {
            std::thread::sleep(std::time::Duration::from_secs(12));
            Err(io::Error::other("the caller should have timed out"))
        }
        _ => Err(io::Error::other("language unavailable")),
    }
}

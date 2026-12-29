// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the private memory of this process consists of: heaps, stacks, what files have of their own, and the rest by size.
use super::MB;
use std::collections::HashMap;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Memory::*;
use windows::Win32::System::ProcessStatus::GetModuleFileNameExW;
use windows::Win32::System::Threading::GetCurrentProcess;

#[derive(Default, Clone)]
struct Piece {
    at: usize,
    private: usize,
    image: bool,
    mapped: bool,
    stack: bool,
    code: bool,
    shared: usize,
}
/// All that was asked of Windows at once, with how much of it is in use.
fn pieces() -> Vec<Piece> {
    let (mut all, mut at): (Vec<Piece>, usize) = (vec![], 0);
    let mut m = MEMORY_BASIC_INFORMATION::default();
    while unsafe { VirtualQuery(Some(at as _), &mut m, size_of_val(&m)) } != 0 {
        at = m.BaseAddress as usize + m.RegionSize;
        if m.State == MEM_FREE {
            continue;
        }
        let base = m.AllocationBase as usize;
        if all.last().is_none_or(|p| p.at != base) {
            all.push(Piece { at: base, image: m.Type == MEM_IMAGE, mapped: m.Type == MEM_MAPPED, ..Default::default() });
        }
        let p = all.last_mut().unwrap();
        if m.State == MEM_COMMIT {
            let writes = m.Protect.0 & (PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY).0 != 0;
            p.stack |= m.Protect.0 & PAGE_GUARD.0 != 0;
            p.code |= m.Protect.0 & (PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE).0 != 0;
            match m.Type {
                MEM_PRIVATE => p.private += m.RegionSize,
                MEM_IMAGE if writes => p.private += m.RegionSize,
                _ => p.shared += m.RegionSize,
            }
        }
    }
    all
}
/// Which heap each piece belongs to, and what of each heap is in use: how many, and how many bytes.
fn heaps(all: &[Piece]) -> (HashMap<usize, usize>, Vec<(usize, usize)>) {
    let mut handles = vec![HANDLE::default(); 256];
    let n = unsafe { GetProcessHeaps(&mut handles) } as usize;
    let (mut of, mut used) = (HashMap::new(), vec![]);
    let base = |a: usize| all[all.partition_point(|p| p.at <= a) - 1].at;
    for (i, h) in handles[..n].iter().enumerate() {
        of.insert(base(h.0 as usize), i);
        let (mut busy, mut e) = ((0, 0), PROCESS_HEAP_ENTRY::default());
        unsafe {
            if HeapLock(*h).is_err() {
                used.push(busy);
                continue;
            }
            while HeapWalk(*h, &mut e).is_ok() {
                of.insert(base(e.lpData as usize), i);
                if e.wFlags as u32 & 4 != 0 {
                    busy = (busy.0 + 1, busy.1 + e.cbData as usize);
                }
            }
            let _ = HeapUnlock(*h);
        }
        used.push(busy);
    }
    (of, used)
}
pub fn say(what: &str) {
    let all = pieces();
    let (of, used) = heaps(&all);
    let sum = |f: &dyn Fn(&Piece) -> bool| all.iter().filter(|p| f(p)).map(|p| p.private).sum::<usize>() as f64 / MB;
    let heap = |p: &Piece| of.contains_key(&p.at) && !p.image && !p.mapped;
    let rest = |p: &Piece| !heap(p) && !p.image && !p.mapped && !p.stack;
    println!(
        "{what}: heaps {:.1} MB, stacks {:.1} ({}), files {:.1}, code made here {:.1}, the rest {:.1}, shared sections {:.1}",
        sum(&heap),
        sum(&|p| p.stack && !heap(p)),
        all.iter().filter(|p| p.stack && !heap(p)).count(),
        sum(&|p| p.image),
        sum(&|p| rest(p) && p.code),
        sum(&|p| rest(p) && !p.code),
        all.iter().filter(|p| p.mapped).map(|p| p.shared).sum::<usize>() as f64 / MB,
    );
    for (i, (n, bytes)) in used.iter().enumerate() {
        let has: usize = all.iter().filter(|p| heap(p) && of[&p.at] == i).map(|p| p.private).sum();
        if has > 300 << 10 {
            println!("  heap {i}: {:.1} MB, in use {:.1} in {n}", has as f64 / MB, *bytes as f64 / MB);
        }
    }
    let mut sizes: HashMap<(usize, bool), usize> = HashMap::new();
    all.iter().filter(|p| rest(p) && p.private > 0).for_each(|p| *sizes.entry((p.private >> 10, p.code)).or_default() += 1);
    let mut sizes: Vec<_> = sizes.into_iter().collect();
    sizes.sort_unstable_by_key(|((kb, _), n)| std::cmp::Reverse(kb * n));
    let line: Vec<String> = sizes.iter().take(24).map(|((kb, code), n)| format!("{n}×{kb}K{}", if *code { " code" } else { "" })).collect();
    println!("  the rest: {}", line.join(", "));
    let mut files: Vec<(usize, String)> = all.iter().filter(|p| p.image).map(|p| (p.private, file(p.at))).collect();
    files.sort_unstable_by_key(|f| std::cmp::Reverse(f.0));
    println!("  files: {}", files.iter().take(12).map(|(b, n)| format!("{n} {}K", b >> 10)).collect::<Vec<_>>().join(", "));
}
fn file(at: usize) -> String {
    let mut b = [0; 300];
    let n = unsafe { GetModuleFileNameExW(Some(GetCurrentProcess()), Some(windows::Win32::Foundation::HMODULE(at as _)), &mut b) } as usize;
    String::from_utf16_lossy(&b[..n]).rsplit('\\').next().unwrap_or_default().to_owned()
}

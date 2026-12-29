// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Whether the lists of the programs on this computer can be read. It prints numbers only: what is in them is nobody's business.
//! `cargo run -p smooth-platform --example jumps`
use smooth_core::jump;
use smooth_platform::{apps, jumps, wins};
use std::collections::HashSet;
use std::time::Instant;
use windows::core::HSTRING;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::*;

fn main() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let place = jumps::place().unwrap();
    let files = |dir: &str| std::fs::read_dir(place.join(dir)).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some()).collect::<Vec<_>>();
    let (custom, seen) = (files("CustomDestinations"), files("AutomaticDestinations"));
    let (mut groups, mut links, mut untitled, mut nowhere, mut none, mut packed, mut small) = (0, 0, 0, 0, 0, 0, 0);
    for f in &custom {
        let b = std::fs::read(f).unwrap();
        let all = jump::custom(&b);
        if all.is_empty() && b.len() < 32 {
            small += 1;
        } else if all.is_empty() {
            none += 1;
            println!("  not read: {} bytes that begin with {:02x?}", b.len(), &b[..b.len().min(24)]);
        }
        groups += all.len();
        for l in all.iter().flat_map(|g| &g.links).filter(|l| !l.line) {
            links += 1;
            untitled += l.title.is_empty() as usize;
            nowhere += (l.target.is_empty()) as usize;
            packed += (!l.context.is_empty()) as usize;
        }
        // How far it was understood.
        let said = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        if all.len() < said {
            println!("  {} of {said} groups, kinds {:?}", all.len(), all.iter().map(|g| (std::mem::discriminant(&g.kind), g.links.len())).collect::<Vec<_>>());
        }
    }
    println!(
        "{} registered lists ({small} empty, {none} not understood): {groups} groups, {links} shortcuts, {untitled} without a title, {nowhere} without a path, {packed} of packaged apps",
        custom.len()
    );
    for f in &seen {
        let b = std::fs::read(f).unwrap();
        let t = Instant::now();
        let all = jump::automatic(&b);
        println!("  {:>8} bytes: {:>3} files, {} pinned, {:?}", b.len(), all.len(), all.iter().filter(|d| d.pin.is_some()).count(), t.elapsed());
    }
    let there: HashSet<String> = custom.iter().chain(&seen).filter_map(|p| Some(p.file_stem()?.to_str()?.to_string())).collect();
    let apps = apps::installed();
    let found = apps.iter().filter(|a| jumps::names(std::slice::from_ref(&a.id)).iter().any(|n| there.contains(&jump::name(n)))).count();
    println!("{} apps, {found} of them have a list by their id", apps.len());
    println!("Windows shows recent files: {}", jumps::allowed());
    for a in &apps {
        let t = Instant::now();
        let list = jumps::read(&place, &[a.id.clone(), a.target.clone()], true);
        let time = t.elapsed();
        if list.is_empty() {
            continue;
        }
        // What Windows says of the same program.
        let windows = unsafe {
            let l: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER).unwrap();
            let _ = l.SetAppID(&HSTRING::from(&a.id));
            l.GetList::<IObjectArray>(ADLT_RECENT, 0).and_then(|l| l.GetCount()).unwrap_or(0)
        };
        println!(
            "  an app: {:?}, icons {}, Windows knows {windows} files, {time:?}",
            list.iter().map(|s| s.entries.len()).collect::<Vec<_>>(),
            list.iter().flat_map(|s| &s.entries).filter(|e| e.icon.is_some()).count()
        );
    }
    let _ = wins::foreground();
}

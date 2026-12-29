use windows::Win32::UI::WindowsAndMessaging::{CreateIcon, HICON};

const CHINESE: [&[u8; 12]; 12] = [
    b".....##.....", b".....##.....", b".##########.", b".##..##..##.",
    b".##..##..##.", b".##..##..##.", b".##########.", b".....##.....",
    b".....##.....", b".....##.....", b".....##.....", b"............",
];
const ENGLISH: [&[u8; 12]; 12] = [
    b"...#....#...", b".##########.", b"...#....#...", b".....##.....",
    b"..########..", b"..#..##..#..", b"..#..##..#..", b".##########.",
    b".....##.....", b"....#..#....", b"...#....#...", b".##......##.",
];

pub(super) fn create(english: bool) -> windows::core::Result<HICON> {
    let glyph = if english { ENGLISH } else { CHINESE };
    // Monochrome icon: transparent background, white glyph, black outline.
    // Each 16-pixel scanline occupies two bytes in both masks.
    let mut and_mask = [0xffu8; 32];
    let mut xor_mask = [0u8; 32];
    for (y, row) in glyph.iter().enumerate() {
        for (x, &pixel) in row.iter().enumerate() {
            if pixel != b'#' {
                continue;
            }
            let (x, y) = (x + 2, y + 2);
            for yy in y - 1..=y + 1 {
                for xx in x - 1..=x + 1 {
                    and_mask[yy * 2 + xx / 8] &= !(0x80 >> (xx % 8));
                }
            }
            xor_mask[y * 2 + x / 8] |= 0x80 >> (x % 8);
        }
    }
    let instance: windows::Win32::Foundation::HINSTANCE = super::module_handle().into();
    unsafe { CreateIcon(instance, 16, 16, 1, 1, and_mask.as_ptr(), xor_mask.as_ptr()) }
}

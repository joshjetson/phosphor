"""Turn the built firmware into a .uf2 file for a Pico 2.

    python3 firmware/uf2.py <built firmware ELF> phosphor-deck.uf2

A Pico 2 held in BOOTSEL mode while it is plugged in shows up as a drive
called RP2350; dragging a .uf2 onto it loads the firmware, with nothing
else to install. picotool does the same conversion (`picotool uf2
convert`); this is the same format in a page of Python, so the release
build and anyone without picotool can make the file too.

The format is 512-byte blocks, each carrying 256 bytes of flash and the
address they go to, tagged with the RP2350's family number. The output is
byte for byte what picotool 2.3's `uf2 convert` writes for the same file.
"""
import struct
import sys

MAGIC_START0 = 0x0A324655
MAGIC_START1 = 0x9E5D5157
MAGIC_END = 0x0AB16F30
FLAG_FAMILY = 0x00002000
FAMILY_RP2350_ARM_S = 0xE48BFF59
PAGE = 256
FLASH_START = 0x10000000
FLASH_END = 0x12000000


def flash_image(elf):
    """The bytes the ELF puts in flash, by address: every loadable segment's
    file contents at its load (physical) address."""
    if elf[:4] != b"\x7fELF" or elf[4] != 1:
        raise SystemExit("not a 32-bit ELF file")
    phoff, = struct.unpack_from("<I", elf, 0x1C)
    phentsize, phnum = struct.unpack_from("<HH", elf, 0x2A)
    pages = {}
    for i in range(phnum):
        kind, offset, _vaddr, paddr, filesz, _memsz, _flags, _align = struct.unpack_from("<8I", elf, phoff + i * phentsize)
        if kind != 1 or filesz == 0:
            continue
        if not FLASH_START <= paddr < FLASH_END:
            raise SystemExit(f"a segment loads at {paddr:#x}, outside flash")
        data = elf[offset:offset + filesz]
        for at in range(len(data)):
            addr = paddr + at
            page = pages.setdefault(addr - addr % PAGE, bytearray(PAGE))
            page[addr % PAGE] = data[at]
    return pages


def block(addr, payload, number, total, family):
    head = struct.pack("<8I", MAGIC_START0, MAGIC_START1, FLAG_FAMILY, addr, PAGE, number, total, family)
    return head + payload.ljust(476, b"\0") + struct.pack("<I", MAGIC_END)


def uf2(elf):
    pages = flash_image(elf)
    out = []
    for n, addr in enumerate(sorted(pages)):
        out.append(block(addr, bytes(pages[addr]), n, len(pages), FAMILY_RP2350_ARM_S))
    return b"".join(out)


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    elf = open(sys.argv[1], "rb").read()
    data = uf2(elf)
    open(sys.argv[2], "wb").write(data)
    print(f"{sys.argv[2]}: {len(data) // 512} blocks of firmware")


if __name__ == "__main__":
    main()

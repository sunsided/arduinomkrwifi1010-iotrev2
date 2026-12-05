/* ATSAMD21G18A behind the Arduino SAM-BA bootloader. */
MEMORY
{
  /* The bootloader occupies the first 8 KiB (BOOTPROT-protected). */
  FLASH : ORIGIN = 0x00002000, LENGTH = 256K - 8K
  RAM   : ORIGIN = 0x20000000, LENGTH = 32K
}

/* Keep the last RAM word free: the bootloader's double-tap / 1200-baud magic lives at 0x20007FFC.
   cortex-m-rt needs 8-byte stack alignment, so the stack starts one word lower still. */
_stack_start = 0x20007FF8;

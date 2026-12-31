# os: programs without Windows, systems, drivers: `kin build --os`
keys: os system operating kernel boot uefi bare metal driver interrupt port hardware paging memory address msr cr3 idt gdt scheduler framebuffer efi systemowy jądro sterownik przerwanie przerwania sprzęt system operacyjny
`kin build main.kin --os` makes `main.efi`, which a computer with UEFI starts by itself, and `main.img`, a disk with it for a stick or a virtual machine. The whole language works there: texts, lists, maps, things, `json`, `bg`, `sleep`, `clock`, `ask`. Files, windows, websites, other programs, `sin` and `pow` need Windows and say so. In `kin run` every `os.` stops with R16.
```kin
to tick(n:int)
 os.put_port(0x20,1,0x20)

start
 v=os.screen()
 say "screen",v.len
 if v.len==4 and os.leave()
  each y in 0..v[2]:each x in 0..v[1]:os.put(uint(v[0]+4*(y*v[3]+x)),4,x*255/v[1])
  os.on(32,dll.entry(tick))
  os.interrupts(true)
  while true:os.halt()
```
Firmware: `os.screen()` -> [address, width, height, pixels in a line], a pixel is 4 bytes 0xRRGGBB, [] without one   `os.memory()` -> [address, pages of 4 KB, kind, ...], kind 7 is free   `os.acpi()` -> uint   `os.leave()` -> flag: the firmware ends, the computer is yours; then `say` goes to the first serial port, `ask` gets nothing. Ask for the screen before it.
Hardware: `os.get_port(port,bytes)` -> int   `os.put_port(port,bytes,value)`   `os.get(at,bytes)` -> int   `os.put(at,bytes,value)`: memory of devices, never left out or moved; bytes are 1, 2, 4, in memory also 8.
Processor: `os.cpu(name)` -> int: cr0 cr2 cr3 cr4 flags cs ticks   `os.set_cpu(name,value)`: cr0 cr3 cr4   `os.msr(n)` -> int   `os.set_msr(n,value)`   `os.load("gdt"|"idt",at,bytes)`: a gdt has code at 8 and data at 16   `os.load("tss",number,0)`   `os.forget(at)`: invlpg   `os.halt()`: until the next interrupt   `os.interrupts(flag)`   `os.power("off"|"restart")`
Interrupts: `os.on(n,dll.entry(f))` with `to f(n:int)`. It may use everything, also lists and texts; tell the controller that it is done. An exception without a function of yours stops the program and names the kind and the address.
Memory: `os.room(bytes)` -> uint, empty, at a whole page   `os.drop(at)`
Tasks: `os.stack(dll.entry(f),x,bytes)` -> uint: a stack on which `f(x)` begins   `os.switch(keep_at,stack)`: writes the present stack to the address `keep_at` and goes on with the other one. `f` must not return.
One processor works; `bg` runs its task at once. An error stays on the screen; a good end turns the computer off. Addresses are not checked: a wrong one breaks the program.

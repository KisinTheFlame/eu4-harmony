//! Native C++ SEH wrappers (`native.cpp`), x64 assembly trampolines
//! (`observer.asm`), and vendored MinHook compiled once as feature-free static
//! libraries so feature switches on downstream core crates never re-invoke
//! MSVC or MASM.

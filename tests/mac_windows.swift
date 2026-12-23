// Prints the number of normal windows on screen and the activation policy (0 regular, 1 accessory) of a process.
import AppKit
let pid = Int32(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
let mine = list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }
print(mine.count, NSRunningApplication(processIdentifier: pid)?.activationPolicy.rawValue ?? -1)

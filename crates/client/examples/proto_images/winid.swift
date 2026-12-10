// Numéro de fenêtre (CGWindowID) de la plus grande fenêtre d'un processus,
// pour `screencapture -l`. Usage : swift winid.swift <pid>
// Lecture seule : ni clic, ni déplacement de fenêtre. Toutes les couches
// sont lues : la fenêtre du prototype est un panneau (couche 101).
import CoreGraphics
import Foundation

let pid = Int(CommandLine.arguments[1]) ?? -1
let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
var best: (Int, Double, Int)? = nil
for w in list {
    if let p = w[kCGWindowOwnerPID as String] as? Int, p == pid,
       let n = w[kCGWindowNumber as String] as? Int
    {
        let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
        let area = ((b["Width"] as? Double) ?? 0) * ((b["Height"] as? Double) ?? 0)
        let layer = (w[kCGWindowLayer as String] as? Int) ?? 0
        if best == nil || area > best!.1 { best = (n, area, layer) }
    }
}
if let b = best { print("\(b.0) aire=\(b.1) couche=\(b.2)") }

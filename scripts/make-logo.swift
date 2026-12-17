import Foundation
import CoreGraphics
import ImageIO
import UniformTypeIdentifiers

let size: CGFloat = 1024
let colorSpace = CGColorSpaceCreateDeviceRGB()

guard let ctx = CGContext(
    data: nil,
    width: Int(size),
    height: Int(size),
    bitsPerComponent: 8,
    bytesPerRow: 0,
    space: colorSpace,
    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
    fatalError("Could not create bitmap context")
}

func rgb(_ hex: UInt32, _ alpha: CGFloat = 1) -> CGColor {
    CGColor(
        colorSpace: colorSpace,
        components: [
            CGFloat((hex >> 16) & 0xff) / 255,
            CGFloat((hex >> 8) & 0xff) / 255,
            CGFloat(hex & 0xff) / 255,
            alpha,
        ]
    )!
}

func rounded(_ rect: CGRect, _ radius: CGFloat) -> CGPath {
    CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)
}

func fillRounded(_ rect: CGRect, _ radius: CGFloat, top: UInt32, bottom: UInt32, stroke: CGColor? = nil) {
    ctx.saveGState()
    let path = rounded(rect, radius)
    ctx.addPath(path)
    ctx.clip()
    let gradient = CGGradient(
        colorsSpace: colorSpace,
        colors: [rgb(top), rgb(bottom)] as CFArray,
        locations: [0, 1]
    )!
    ctx.drawLinearGradient(
        gradient,
        start: CGPoint(x: rect.midX, y: rect.maxY),
        end: CGPoint(x: rect.midX, y: rect.minY),
        options: []
    )
    ctx.restoreGState()
    if let stroke {
        ctx.saveGState()
        ctx.addPath(path)
        ctx.setStrokeColor(stroke)
        ctx.setLineWidth(3)
        ctx.strokePath()
        ctx.restoreGState()
    }
}

// ── App tile: dark chassis rounded square with a soft cobalt ambient glow ──
let tile = CGRect(x: 80, y: 80, width: 864, height: 864)
let tilePath = rounded(tile, 196)

ctx.saveGState()
ctx.addPath(tilePath)
ctx.clip()
fillRounded(tile, 196, top: 0x282d37, bottom: 0x121418)

// Ambient cobalt light pooling from the bottom edge.
let glow = CGGradient(
    colorsSpace: colorSpace,
    colors: [rgb(0x0a5ae6, 0.38), rgb(0x0a5ae6, 0.0)] as CFArray,
    locations: [0, 1]
)!
ctx.drawRadialGradient(
    glow,
    startCenter: CGPoint(x: 512, y: 250),
    startRadius: 0,
    endCenter: CGPoint(x: 512, y: 250),
    endRadius: 460,
    options: []
)
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(tilePath)
ctx.setStrokeColor(rgb(0xffffff, 0.09))
ctx.setLineWidth(6)
ctx.strokePath()
ctx.restoreGState()

// ── Key cluster: 3 × 2 keycaps, one cobalt "control" key ──
let keySize: CGFloat = 110
let gap: CGFloat = 22
let clusterWidth = keySize * 3 + gap * 2
let clusterHeight = keySize * 2 + gap
let x0 = (size - clusterWidth) / 2
let y0: CGFloat = 404

func drawKey(x: CGFloat, y: CGFloat, accent: Bool) {
    let rect = CGRect(x: x, y: y, width: keySize, height: keySize)
    ctx.saveGState()
    // Soft drop shadow for physical keycap depth.
    ctx.setShadow(
        offset: CGSize(width: 0, height: accent ? -6 : -10),
        blur: accent ? 42 : 22,
        color: accent ? rgb(0x0a5ae6, 0.85) : rgb(0x000000, 0.45)
    )
    if accent {
        fillRounded(rect, 26, top: 0x4c8dff, bottom: 0x0a5ae6, stroke: rgb(0x9cc0ff, 0.55))
    } else {
        fillRounded(rect, 26, top: 0xffffff, bottom: 0xe6e9f0, stroke: rgb(0xb9c0cc, 0.65))
    }
    ctx.restoreGState()

    // Top bevel highlight on light keycaps.
    if !accent {
        ctx.saveGState()
        let highlight = CGRect(x: x + 14, y: y + keySize - 26, width: keySize - 28, height: 8)
        ctx.addPath(rounded(highlight, 4))
        ctx.setFillColor(rgb(0xffffff, 0.9))
        ctx.fillPath()
        ctx.restoreGState()
    }
}

for row in 0..<2 {
    for col in 0..<3 {
        let x = x0 + CGFloat(col) * (keySize + gap)
        let y = y0 + CGFloat(row) * (keySize + gap)
        let accent = (row == 1 && col == 1)
        drawKey(x: x, y: y, accent: accent)
    }
}

// ── Cobalt under-glow light bar beneath the cluster ──
let bar = CGRect(x: 362, y: 332, width: 300, height: 20)
ctx.saveGState()
ctx.setShadow(offset: .zero, blur: 70, color: rgb(0x0a5ae6, 0.95))
ctx.addPath(rounded(bar, 10))
ctx.setFillColor(rgb(0x2f7bff))
ctx.fillPath()
ctx.restoreGState()

// ── Write PNG ──
guard let cgImage = ctx.makeImage() else { fatalError("Could not render image") }
let output = URL(fileURLWithPath: CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "assets/logo.png")
let dir = output.deletingLastPathComponent()
try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
guard let dest = CGImageDestinationCreateWithURL(output as CFURL, UTType.png.identifier as CFString, 1, nil) else {
    fatalError("Could not create PNG destination")
}
CGImageDestinationAddImage(dest, cgImage, nil)
guard CGImageDestinationFinalize(dest) else { fatalError("Could not write PNG") }
print("Wrote \(output.path)")

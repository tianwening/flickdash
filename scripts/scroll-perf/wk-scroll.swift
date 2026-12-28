import AppKit
import CoreGraphics
import WebKit

// A minimal WKWebView host used by scripts/scroll-perf.mjs.
//
// Arguments: <url> <fixture.js> <probe.js> <view> <scenario> <rate> <screen|auto> <unlock120> <activate>
// The probe runs inside the page, posts `wheel` messages for synthetic
// pixel-precise wheel ticks and returns one JSON line on stdout.
let args = CommandLine.arguments
func argument(_ index: Int, _ fallback: String) -> String {
    index < args.count ? args[index] : fallback
}
let fixturePath = argument(2, "scripts/scroll-perf/fixture.js")
let probePath = argument(3, "scripts/scroll-perf/probe.js")
let fixture = try String(contentsOfFile: fixturePath, encoding: .utf8)
let probe = try String(contentsOfFile: probePath, encoding: .utf8)
let view = argument(4, "emoji")
let scenario = argument(5, "wheel")
let rate = Int(argument(6, "120")) ?? 120
let screenArgument = argument(7, "auto")
let unlock = argument(8, "0") == "1"
let activate = argument(9, "0") == "1"
let url = argument(1, "http://127.0.0.1:1422/")

let app = NSApplication.shared
app.setActivationPolicy(activate ? .regular : .accessory)

class Delegate: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
    weak var webView: WKWebView?
    let rate: Int
    let view: String
    let scenario: String
    let displayHz: Int
    init(rate: Int, view: String, scenario: String, displayHz: Int) {
        self.rate = rate
        self.view = view
        self.scenario = scenario
        self.displayHz = displayHz
    }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        self.webView = webView
        webView.callAsyncJavaScript(
            probe,
            arguments: [
                "rate": rate,
                "scenario": scenario,
                "view": view,
                "displayHz": displayHz,
            ],
            in: nil,
            in: .page
        ) { result in
            switch result {
            case .success(let value): print(value); exit(0)
            case .failure(let error): print(error); exit(1)
            }
        }
    }
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        func number(_ value: Any?) -> Int? {
            if let value = value as? NSNumber { return value.intValue }
            if let value = value as? String { return Int(value) }
            return nil
        }
        guard let webView,
              let eventInfo = message.body as? [String: Any],
              let ticks = number(eventInfo["ticks"]), let dy = number(eventInfo["dy"]),
              let x = number(eventInfo["x"]), let y = number(eventInfo["y"]) else { return }
        // `NSEvent(cgEvent:)` has no window, so AppKit reports its location in
        // the window's local coordinates. Keep the synthetic point local.
        let local = NSPoint(x: x, y: Int(webView.bounds.height) - y)
        let screenHeight = NSScreen.screens.first?.frame.height ?? 0
        for i in 0..<ticks {
            DispatchQueue.main.asyncAfter(deadline: .now() + Double(i) / Double(rate)) {
                guard let event = CGEvent(
                    scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1,
                    wheel1: Int32(dy), wheel2: 0, wheel3: 0
                ) else { return }
                event.location = CGPoint(x: local.x, y: screenHeight - local.y)
                guard let native = NSEvent(cgEvent: event) else { return }
                webView.scrollWheel(with: native)
            }
        }
    }
}

let config = WKWebViewConfiguration()
config.websiteDataStore = .nonPersistent()

// WKWebView prefers page rendering updates near 60 fps by default. The test
// harness may opt out of that WebKit preference so a 120 Hz display can show
// how much headroom the page has; this switch is not part of the app build.
if unlock {
    let preferences = config.preferences
    let prefsClass: AnyObject = WKPreferences.self
    let features = prefsClass.perform(NSSelectorFromString("_features"))?
        .takeUnretainedValue() as? [AnyObject] ?? []
    var found = false
    for feature in features {
        guard let key = feature.value(forKey: "key") as? String,
              key == "PreferPageRenderingUpdatesNear60FPSEnabled" else { continue }
        let selector = NSSelectorFromString("_setEnabled:forFeature:")
        guard let cls = object_getClass(preferences),
              let method = class_getInstanceMethod(cls, selector) else { continue }
        typealias SetEnabled = @convention(c) (AnyObject, Selector, Bool, AnyObject) -> Void
        let call = unsafeBitCast(method_getImplementation(method), to: SetEnabled.self)
        call(preferences, selector, false, feature)
        found = true
    }
    FileHandle.standardError.write("unlock120=\(found)\n".data(using: .utf8)!)
}

let screens = NSScreen.screens
let idx: Int
if screenArgument == "auto" {
    idx = screens.indices.max(by: { screens[$0].maximumFramesPerSecond < screens[$1].maximumFramesPerSecond }) ?? 0
} else {
    idx = min(max(Int(screenArgument) ?? 0, 0), screens.count - 1)
}
let screen = screens[idx]
let delegate = Delegate(
    rate: rate, view: view, scenario: scenario, displayHz: screen.maximumFramesPerSecond
)
config.userContentController.add(delegate, name: "wheel")
config.userContentController.addUserScript(
    WKUserScript(source: fixture, injectionTime: .atDocumentStart, forMainFrameOnly: true)
)
let width: CGFloat = 720
let height: CGFloat = 500
let frame = NSRect(
    x: screen.frame.midX - width / 2,
    y: screen.frame.midY - height / 2,
    width: width,
    height: height
)
let window = NSWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
let webView = WKWebView(
    frame: NSRect(x: 0, y: 0, width: width, height: height), configuration: config
)
webView.navigationDelegate = delegate
window.appearance = NSAppearance(named: ProcessInfo.processInfo.environment["FDPERF_DARK"] == "1" ? .darkAqua : .aqua)
window.contentView = webView
if activate {
    window.makeKeyAndOrderFront(nil)
    NSApp.activate(ignoringOtherApps: true)
} else {
    window.orderFrontRegardless()
}
FileHandle.standardError.write(
    "screen \(idx) maxFps=\(screen.maximumFramesPerSecond) frame=\(screen.frame) rate=\(rate) view=\(view) scenario=\(scenario)\n".data(using: .utf8)!
)
webView.load(URLRequest(url: URL(string: url)!))
DispatchQueue.main.asyncAfter(deadline: .now() + 100) { print("TIMEOUT"); exit(2) }
app.run()

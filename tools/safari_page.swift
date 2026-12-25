// Opens one page in WebKit, the engine of Safari, in a window nobody sees, asks
// it a question a few times and prints what it says, one JSON object a line.
// `tools/safari_check.py` builds and runs it; it needs a Mac and nothing else.
//
//   safari_page <url> <width> <height> <phone: 0|1> <picture prefix|-> <question.js> <seconds> [<seconds> ...]
//
// {"at": 5.2, "answer": ...} or {"at": 5.2, "failed": "..."} after each wait,
// and {"messages": [...]} last: the page's errors, and what did not load.
import Cocoa
import WebKit

final class Watcher: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
  var messages: [String] = []
  func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) { messages.append("\(m.body)") }
  func webView(_ w: WKWebView, didFail n: WKNavigation!, withError e: Error) { messages.append("the page failed: \(e.localizedDescription)") }
  func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) { messages.append("the page did not load: \(e.localizedDescription)") }
  func webViewWebContentProcessDidTerminate(_ w: WKWebView) { messages.append("the page's process died") }
}

func say(_ o: [String: Any]) {
  let d = try! JSONSerialization.data(withJSONObject: o, options: [.sortedKeys])
  print(String(data: d, encoding: .utf8)!); fflush(stdout)
}
func wait(_ s: Double) { RunLoop.main.run(until: Date().addingTimeInterval(s)) }

let a = CommandLine.arguments
guard a.count >= 8, let width = Double(a[2]), let height = Double(a[3]), a.dropFirst(7).allSatisfy({ Double($0) != nil }) else {
  FileHandle.standardError.write("usage: safari_page <url> <width> <height> <phone: 0|1> <picture prefix|-> <question.js> <seconds> ...\n".data(using: .utf8)!)
  exit(2)
}
let question = try! String(contentsOfFile: a[6], encoding: .utf8)
let start = Date()
NSApplication.shared.setActivationPolicy(.prohibited)
let watcher = Watcher()
let settings = WKWebViewConfiguration()
settings.websiteDataStore = .nonPersistent()
func atStart(_ js: String) { settings.userContentController.addUserScript(WKUserScript(source: js, injectionTime: .atDocumentStart, forMainFrameOnly: false)) }
atStart("""
(() => {
  const tell = x => { try { webkit.messageHandlers.watcher.postMessage(String(x).slice(0, 400)); } catch (_) {} };
  addEventListener("error", e => tell(e.message ? e.message + " at " + e.filename + ":" + e.lineno
    : "could not load " + ((e.target || {}).src || (e.target || {}).href)), true);
  addEventListener("unhandledrejection", e => tell("rejected: " + (e.reason && (e.reason.stack || e.reason.message) || e.reason)));
  const was = console.error;
  console.error = (...x) => { tell("console.error: " + x.map(y => y && y.stack || y).join(" ")); was.apply(console, x); };
})();
""")
if a[4] == "1" {
  // What the site asks to know a phone by (`CIVVIS_PHONE`, web/index.html).
  atStart("""
  (() => {
    const real = window.matchMedia.bind(window), none = () => {};
    window.matchMedia = q => /pointer:\\s*coarse/.test(q)
      ? { matches: true, media: q, addEventListener: none, removeEventListener: none, addListener: none, removeListener: none } : real(q);
    Object.defineProperty(Navigator.prototype, "maxTouchPoints", { get: () => 5 });
    Object.defineProperty(Screen.prototype, "width", { get: () => \(Int(width)) });
    Object.defineProperty(Screen.prototype, "height", { get: () => \(Int(height)) });
  })();
  """)
}
settings.userContentController.add(watcher, name: "watcher")
let window = NSWindow(contentRect: NSRect(x: -9000, y: -9000, width: width, height: height), styleMask: [.borderless], backing: .buffered, defer: false)
let view = WKWebView(frame: NSRect(x: 0, y: 0, width: width, height: height), configuration: settings)
// WebKit stops the clock of a page it takes to be covered, and this one is off the screen.
let covered = NSSelectorFromString("_setWindowOcclusionDetectionEnabled:")
if view.responds(to: covered) {
  typealias Setter = @convention(c) (AnyObject, Selector, Bool) -> Void
  unsafeBitCast(view.method(for: covered), to: Setter.self)(view, covered, false)
}
view.navigationDelegate = watcher
window.contentView = view
window.orderBack(nil)
view.load(URLRequest(url: URL(string: a[1])!))

for (i, seconds) in a.dropFirst(7).enumerated() {
  wait(Double(seconds)!)
  let at = (Date().timeIntervalSince(start) * 10).rounded() / 10
  var answered = false
  view.callAsyncJavaScript("return JSON.stringify(\(question))", arguments: [:], in: nil, in: .page) { r in
    switch r {
    case .success(let v):
      let o = (v as? String).flatMap { $0.data(using: .utf8) }.flatMap { try? JSONSerialization.jsonObject(with: $0, options: .fragmentsAllowed) }
      say(["at": at, "answer": o ?? NSNull()])
    case .failure(let e):
      say(["at": at, "failed": "\((e as NSError).userInfo["WKJavaScriptExceptionMessage"] ?? e.localizedDescription)"])
    }
    answered = true
  }
  let end = Date().addingTimeInterval(30)
  while !answered && Date() < end { wait(0.05) }
  if !answered { say(["at": at, "failed": "no answer in 30 s: the page is stuck"]) }
  if a[5] != "-" {
    var taken = false
    view.takeSnapshot(with: nil) { image, _ in
      if let t = image?.tiffRepresentation, let g = NSBitmapImageRep(data: t)?.representation(using: .png, properties: [:]) {
        try? g.write(to: URL(fileURLWithPath: "\(a[5])-\(i + 1).png"))
      }
      taken = true
    }
    let end = Date().addingTimeInterval(20)
    while !taken && Date() < end { wait(0.05) }
  }
}
say(["messages": watcher.messages])

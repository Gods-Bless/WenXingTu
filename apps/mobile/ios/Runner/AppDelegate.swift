import Flutter
import UIKit

@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
  private var storage: FlutterMethodChannel?

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)
    let channel = FlutterMethodChannel(
      name: "org.wenxingtu.mobile/storage",
      binaryMessenger: engineBridge.applicationRegistrar.messenger())
    storage = channel
    channel.setMethodCallHandler { call, reply in
      guard call.method == "root" else {
        reply(FlutterMethodNotImplemented)
        return
      }
      do {
        let files = FileManager.default
        let support = try files.url(
          for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        var directory = support.appendingPathComponent("WenXingTu", isDirectory: true)
        try files.createDirectory(
          at: directory, withIntermediateDirectories: true,
          attributes: [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication,
                       .posixPermissions: 0o700])
        var resources = URLResourceValues()
        resources.isExcludedFromBackup = true
        try directory.setResourceValues(resources)
        reply(directory.path)
      } catch {
        reply(FlutterError(code: "storage", message: "无法打开本机档案。", details: nil))
      }
    }
  }
}

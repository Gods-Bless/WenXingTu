import Darwin
import Foundation
import Testing
import UIKit

@Suite(.serialized)
struct RunnerTests {
  @Test func nativeBridgeIsRetainedByLinker() throws {
    let app = try #require(dlopen(nil, RTLD_NOW))
    defer { dlclose(app) }
    #expect(dlsym(app, "wxt_call") != nil)
    #expect(dlsym(app, "wxt_free") != nil)
  }

  @Test @MainActor func profileStorageIsPrivateAndNotBackedUp() async throws {
    let files = FileManager.default
    let support = try files.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: false)
    let root = support.appendingPathComponent("WenXingTu", isDirectory: true)
    // Wait for Flutter's storage channel to run on a clean install.
    for _ in 0..<100 {
      if files.fileExists(atPath: root.path),
        try root.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true {
        break
      }
      try await Task.sleep(nanoseconds: 100_000_000)
    }
    let flags = try root.resourceValues(forKeys: [.isExcludedFromBackupKey, .isDirectoryKey])
    #expect(flags.isDirectory == true)
    #expect(flags.isExcludedFromBackup == true)
    let attributes = try files.attributesOfItem(atPath: root.path)
    let mode = try #require(attributes[.posixPermissions] as? NSNumber)
    #expect(mode.intValue & 0o077 == 0)
  }

  @Test @MainActor func inactiveSceneCoversAndRestoresTheWindow() async throws {
    func activeWindow() -> UIWindow? {
      UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        .first { $0.activationState == .foregroundActive }?.windows.first { $0.isKeyWindow }
    }
    for _ in 0..<100 {
      if activeWindow() != nil { break }
      try await Task.sleep(nanoseconds: 100_000_000)
    }
    let window = try #require(activeWindow())
    let scene = try #require(window.windowScene)
    let center = NotificationCenter.default
    let restore = { center.post(name: UIScene.didActivateNotification, object: scene) }
    defer { restore() }
    for _ in 0..<2 {
      center.post(name: UIScene.willDeactivateNotification, object: scene)
    }
    let curtains = window.subviews.filter { $0.accessibilityIdentifier == "wxt.privacy" }
    #expect(curtains.count == 1)
    let cover = try #require(curtains.first)
    #expect(cover === window.subviews.last)
    #expect(cover.frame == window.bounds)
    #expect(cover.accessibilityViewIsModal)
    restore()
    #expect(cover.superview == nil)
  }
}

import Flutter
import UIKit

// Observe the scene without overriding Flutter's lifecycle forwarding.
class SceneDelegate: FlutterSceneDelegate {
  private var cover: UIView?

  override init() {
    super.init()
    NotificationCenter.default.addObserver(
      self, selector: #selector(hideProfile(_:)), name: UIScene.willDeactivateNotification, object: nil)
    NotificationCenter.default.addObserver(
      self, selector: #selector(showProfile(_:)), name: UIScene.didActivateNotification, object: nil)
  }

  @objc private func hideProfile(_ event: Notification) {
    guard let window, let scene = event.object as? UIWindowScene,
      scene === window.windowScene, cover == nil else { return }
    let curtain = UIView(frame: window.bounds)
    curtain.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    curtain.backgroundColor = .systemBackground
    curtain.accessibilityIdentifier = "wxt.privacy"
    curtain.accessibilityViewIsModal = true
    curtain.isAccessibilityElement = true
    curtain.accessibilityLabel = "问星图已暂停"
    window.addSubview(curtain)
    cover = curtain
  }

  @objc private func showProfile(_ event: Notification) {
    guard let scene = event.object as? UIWindowScene, scene === window?.windowScene else { return }
    cover?.removeFromSuperview()
    cover = nil
  }
}

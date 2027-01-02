# Changelog

All notable changes to rustname are documented in this file.

## 0.1.4

- Windows Explorer integration, single-instance selection batching, autostart, and Inno Setup installer.
- Fix installer startup by requesting an existing app shutdown only after Inno Setup initializes `{app}`.
- Windows app starts without a console; Explorer selections wait for the full batching interval before showing the preview.
- Correctly clean release tokens from selected folder names without treating them as file extensions.

## 0.1.2

- Fix Inno Setup startup and provide a per-user Windows installer.

## 0.1.0

- Initial workspace and core naming engine.
- egui preview, tray shell, drag-and-drop, and settings.
- Windows, Linux, and macOS integration.
- Data-driven naming fixtures and idempotency tests.
- GitHub CI, release automation, and dependency update configuration.

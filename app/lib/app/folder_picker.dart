import 'package:file_selector/file_selector.dart' as fs;
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'call_result.dart';

/// Opens a directory chooser and returns the path, or null when cancelled.
typedef DirectoryChooser = Future<String?> Function();

/// Grants a picked folder to the daemon (desktop only).
typedef GrantAdd = Future<CallResult<String>> Function(String path);

/// How the user gives LemuSync a folder (D48 desktop, D63 Android). The
/// platform is decided when this is built, never in a widget.
abstract class FolderPicker {
  /// Asks the user for the emulator's folder. True when a folder was granted,
  /// false when cancelled or refused.
  Future<bool> pickEmulatorFolder(String emulator);

  /// Whether Android still holds the persisted read and write grant.
  Future<bool> hasEmulatorFolder(String emulator);

  /// A directory for local-folder storage (desktop). Null when cancelled or
  /// not supported.
  Future<String?> pickDirectory();

  /// Whether the local-folder storage option exists (false on Android, D64).
  bool get supportsLocalFolder;

  /// Whether saves wait for an explicit Apply (Android, D63).
  bool get needsApply;
}

/// The real picker: the `lemusync/folders` channel on Android, `file_selector`
/// plus a daemon grant on desktop.
class PlatformFolderPicker implements FolderPicker {
  PlatformFolderPicker({
    TargetPlatform? platform,
    this._grantAdd,
    DirectoryChooser? chooser,
    this._channel = const MethodChannel('lemusync/folders'),
  }) : _android = (platform ?? defaultTargetPlatform) == TargetPlatform.android,
       _chooser = chooser ?? _systemChooser;

  final bool _android;
  final GrantAdd? _grantAdd;
  final DirectoryChooser _chooser;
  final MethodChannel _channel;

  static Future<String?> _systemChooser() => fs.getDirectoryPath();

  @override
  bool get supportsLocalFolder => !_android;

  @override
  bool get needsApply => _android;

  @override
  Future<bool> pickEmulatorFolder(String emulator) async {
    try {
      if (_android) {
        final ok = await _channel.invokeMethod<bool>('pickTree', {
          'emulator': emulator,
        });
        return ok ?? false;
      }
      final grant = _grantAdd;
      final dir = await _chooser();
      if (dir == null || grant == null) return false;
      return await grant(dir) is CallOk<String>;
    } on Object catch (e) {
      debugPrint('folder pick failed: ${e.runtimeType}');
      return false;
    }
  }

  @override
  Future<bool> hasEmulatorFolder(String emulator) async {
    if (!_android) return false;
    try {
      return await _channel.invokeMethod<bool>('hasTree', {
            'emulator': emulator,
          }) ??
          false;
    } on Object catch (e) {
      debugPrint('folder grant check failed: ${e.runtimeType}');
      return false;
    }
  }

  @override
  Future<String?> pickDirectory() async {
    if (_android) return null;
    try {
      return await _chooser();
    } on Object catch (e) {
      debugPrint('folder pick failed: ${e.runtimeType}');
      return null;
    }
  }
}

/// A picker for tests: answers [pick] and records the emulators asked.
class FakeFolderPicker implements FolderPicker {
  FakeFolderPicker({
    this.supportsLocalFolder = true,
    this.needsApply = false,
    this.pick = true,
    this.directory,
  });

  @override
  final bool supportsLocalFolder;
  @override
  final bool needsApply;
  bool pick;
  bool hasGrant = false;
  String? directory;
  final List<String> picked = [];

  @override
  Future<bool> pickEmulatorFolder(String emulator) async {
    picked.add(emulator);
    if (pick) hasGrant = true;
    return pick;
  }

  @override
  Future<bool> hasEmulatorFolder(String emulator) async => hasGrant;

  @override
  Future<String?> pickDirectory() async => directory;
}

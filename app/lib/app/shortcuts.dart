import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'destination.dart';

class DestinationIntent extends Intent {
  const DestinationIntent(this.destination);
  final Destination destination;
}

/// Ctrl/Cmd+R: ask the daemon to sync now (only when online).
class SyncNowIntent extends Intent {
  const SyncNowIntent();
}

const _digits = [
  LogicalKeyboardKey.digit1,
  LogicalKeyboardKey.digit2,
  LogicalKeyboardKey.digit3,
  LogicalKeyboardKey.digit4,
  LogicalKeyboardKey.digit5,
];

/// Ctrl/Cmd+digit for each of [built] (the digit is the destination's place
/// in navigation order), and Ctrl/Cmd+, for Settings when it is built. An
/// unbuilt destination has no shortcut, so the key does nothing.
Map<ShortcutActivator, Intent> destinationShortcuts(
  Iterable<Destination> built,
) => {
  for (final d in built) ...{
    SingleActivator(_digits[d.index], control: true): DestinationIntent(d),
    SingleActivator(_digits[d.index], meta: true): DestinationIntent(d),
    if (d == Destination.settings) ...{
      const SingleActivator(LogicalKeyboardKey.comma, control: true):
          const DestinationIntent(Destination.settings),
      const SingleActivator(LogicalKeyboardKey.comma, meta: true):
          const DestinationIntent(Destination.settings),
    },
  },
};

/// Ctrl+R and Cmd+R.
final Map<ShortcutActivator, Intent> syncShortcuts = {
  const SingleActivator(LogicalKeyboardKey.keyR, control: true):
      const SyncNowIntent(),
  const SingleActivator(LogicalKeyboardKey.keyR, meta: true):
      const SyncNowIntent(),
};

/// Ctrl/Cmd+F: focus the Games search field (desktop only).
class FindIntent extends Intent {
  const FindIntent();
}

/// Ctrl+F on Linux and Windows, Cmd+F on macOS. Nothing on Android and iOS,
/// where there is no hardware shortcut to promise.
Map<ShortcutActivator, Intent> findShortcuts() =>
    switch (defaultTargetPlatform) {
      TargetPlatform.linux || TargetPlatform.windows => {
        const SingleActivator(LogicalKeyboardKey.keyF, control: true):
            const FindIntent(),
      },
      TargetPlatform.macOS => {
        const SingleActivator(LogicalKeyboardKey.keyF, meta: true):
            const FindIntent(),
      },
      _ => const {},
    };

/// Carries a find request from the shell to the screen showing a search field.
class FindRequests extends ChangeNotifier {
  void request() => notifyListeners();
}

/// Hands the shell's [FindRequests] down to its body.
class FindScope extends InheritedWidget {
  const FindScope({super.key, required this.requests, required super.child});

  final FindRequests requests;

  static FindRequests? maybeOf(BuildContext context) =>
      context.getInheritedWidgetOfExactType<FindScope>()?.requests;

  @override
  bool updateShouldNotify(FindScope old) => requests != old.requests;
}

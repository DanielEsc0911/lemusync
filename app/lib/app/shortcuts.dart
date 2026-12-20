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

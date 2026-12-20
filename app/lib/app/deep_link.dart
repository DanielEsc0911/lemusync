import 'package:flutter/services.dart';

import 'destination.dart';

/// The channel the Linux runner forwards a second launch's link on
/// (`app/linux/runner/my_application.cc`).
const linkChannelName = 'lemusync/link';

const _channel = MethodChannel(linkChannelName);

/// Longer input is not a link we make (navigation §Deep links).
const _maxLinkLength = 256;

/// The destination a `lemusync://` link opens. Links only navigate
/// (navigation §Deep links, security §Profiles, deep links, launching);
/// anything unknown opens Home.
Destination destinationForLink(String? link) {
  if (link == null || link.length > _maxLinkLength) return Destination.home;
  final uri = Uri.tryParse(link);
  if (uri == null ||
      uri.scheme != 'lemusync' ||
      (uri.path.isNotEmpty && uri.path != '/') ||
      uri.hasQuery ||
      uri.hasFragment) {
    return Destination.home;
  }
  return switch (uri.host) {
    'games' => Destination.games,
    // The caller maps it to Home while Settings is not built.
    'settings' => Destination.settings,
    _ => Destination.home,
  };
}

/// The destination the app starts on: its first argument, if any.
Destination initialDestination(List<String> args) =>
    args.isEmpty ? Destination.home : destinationForLink(args.first);

/// Calls [onDestination] for every link a later launch forwards. One
/// listener at a time; [stopLinks] removes it.
void listenForLinks(void Function(Destination) onDestination) {
  _channel.setMethodCallHandler((call) async {
    final link = call.arguments;
    if (call.method == 'open' && link is String) {
      onDestination(destinationForLink(link));
    }
    return null;
  });
}

void stopLinks() => _channel.setMethodCallHandler(null);

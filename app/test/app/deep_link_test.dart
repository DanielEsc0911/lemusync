import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_shell.dart';
import 'package:lemusync/app/deep_link.dart';
import 'package:lemusync/app/destination.dart';
import 'package:lemusync/main.dart';

import '../support/fake_link.dart';
import '../support/fonts.dart';

void main() {
  setUpAll(loadBrandFonts);

  test('known links open their destination', () {
    expect(destinationForLink('lemusync://games'), Destination.games);
    expect(destinationForLink('lemusync://games/'), Destination.games);
    expect(destinationForLink('LEMUSYNC://GAMES'), Destination.games);
    expect(destinationForLink('lemusync://home'), Destination.home);
    expect(destinationForLink('lemusync://settings'), Destination.settings);
  });

  test('anything else opens Home', () {
    for (final link in [
      null,
      '',
      'games',
      'https://games',
      'lemusync://games/123',
      'lemusync:games',
      '--help',
      'lemusync://${'g' * 5000}',
      '::not a uri::',
    ]) {
      expect(destinationForLink(link), Destination.home, reason: '$link');
    }
  });

  test('the first argument picks the start destination', () {
    expect(initialDestination(const []), Destination.home);
    expect(initialDestination(const ['lemusync://games']), Destination.games);
    expect(
      initialDestination(const ['--x', 'lemusync://games']),
      Destination.home,
    );
  });

  Future<void> sendLink(WidgetTester tester, Object? argument) async {
    final message = const StandardMethodCodec().encodeMethodCall(
      MethodCall('open', argument),
    );
    await tester.binding.defaultBinaryMessenger.handlePlatformMessage(
      linkChannelName,
      message,
      (_) {},
    );
    await tester.pumpAndSettle();
  }

  Destination current(WidgetTester tester) =>
      tester.widget<AppShell>(find.byType(AppShell)).current;

  testWidgets('starts on the initial destination', (tester) async {
    await tester.pumpWidget(
      LemuSyncApp(
        link: FakeDaemonLink(),
        locale: const Locale('en'),
        initial: Destination.games,
      ),
    );
    await tester.pumpAndSettle();
    expect(current(tester), Destination.games);
  });

  testWidgets('a forwarded link switches the destination', (tester) async {
    await tester.pumpWidget(
      LemuSyncApp(link: FakeDaemonLink(), locale: const Locale('en')),
    );
    await tester.pumpAndSettle();
    expect(current(tester), Destination.home);
    await sendLink(tester, 'lemusync://games');
    expect(current(tester), Destination.games);
    await sendLink(tester, 'lemusync://nope');
    expect(current(tester), Destination.home);
    await sendLink(tester, 42); // not a string: ignored
    expect(current(tester), Destination.home);
  });

  testWidgets('settings link opens Settings (built in 3d Task 9)', (
    tester,
  ) async {
    await tester.pumpWidget(
      LemuSyncApp(link: FakeDaemonLink(), locale: const Locale('en')),
    );
    await tester.pumpAndSettle();
    await sendLink(tester, 'lemusync://games');
    await sendLink(tester, 'lemusync://settings');
    expect(current(tester), Destination.settings);
  });
}

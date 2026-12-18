import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/play.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/components/lease_badge.dart';
import 'package:lemusync/screens/games/games_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../games/game_detail_test.dart' show history2;
import '../games/games_screen_test.dart' show entry;
import '../harness.dart';
import 'resolve_test.dart' show conflict;

PlayUpdate lease({bool stale = false}) => PlayUpdate.question(
  PlayQuestionDto.lease(by: 'phone', agoS: BigInt.from(300), stale: stale),
);

PlayUpdate conflictQ() =>
    PlayUpdate.question(PlayQuestionDto.conflict(conflict: conflict()));

PlayUpdate done({bool unchanged = false}) => PlayUpdate.done(
  PlayResultDto(
    exitCode: 0,
    pulled: MovedDto(version: null, files: 0, bytes: BigInt.zero),
    uploaded: MovedDto(
      version: unchanged ? null : 'v9',
      files: 2,
      bytes: BigInt.from(1500000),
    ),
    lease: PlayLeaseDto.held,
  ),
);

/// The progress ring never settles: pump a bounded time instead.
Future<void> settle(WidgetTester t) async {
  await t.pump();
  await t.pump(const Duration(milliseconds: 600));
}

void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;
  late AppController c;

  Future<void> pump(
    WidgetTester t, {
    double width = 390,
    String locale = 'en',
    FolderPicker? picker,
    List<String> players = const ['Daniel'],
    bool launchable = true,
  }) async {
    t.view.physicalSize = Size(width, 900);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    link = FakeDaemonLink()
      ..nextHistory = CallOk(history2())
      ..nextLeases = const CallOk([]);
    c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(
      t,
      link,
      st: status(dto.StateDto.synced, lastSyncMs: 1),
      players: players,
    );
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry('botw', name: 'Zelda', streams: [0], launchable: launchable),
            entry('mk8', name: 'Mario Kart', launchable: launchable),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(
      harness(
        c,
        GamesScreen(clock: () => now),
        width: width,
        height: 900,
        locale: locale,
        picker: picker,
      ),
    );
    await t.pump();
  }

  /// Taps Play on the first card (Zelda) and returns its session.
  Future<FakePlaySession> play(WidgetTester t) async {
    await t.tap(find.byTooltip('Play').first);
    await settle(t);
    return link.plays.last;
  }

  /// Closes the sheet by tapping the barrier above it.
  Future<void> dismiss(WidgetTester t) async {
    await t.tapAt(const Offset(195, 10));
    await settle(t);
  }

  group('play sheet', () {
    testWidgets('starts the session for the only player and shows pulling', (
      t,
    ) async {
      await pump(t);
      await play(t);
      expect(link.calls, contains('play Daniel ryujinx botw'));
      expect(find.text('Play Zelda'), findsOneWidget);
      expect(find.text('Getting the latest save…'), findsOneWidget);
    });

    testWidgets('each step renders', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(const PlayUpdate.step(PlayStepDto.waitingForLease));
      await t.pump();
      expect(find.textContaining('Waiting for the other device'), findsOne);
      s.push(const PlayUpdate.step(PlayStepDto.playing));
      await t.pump();
      expect(find.textContaining('The emulator is running'), findsOneWidget);
      s.push(const PlayUpdate.step(PlayStepDto.uploading));
      await t.pump();
      expect(find.text('Uploading your save…'), findsOneWidget);
    });

    testWidgets('a live lease offers Wait and Play anyway, not Take over', (
      t,
    ) async {
      await pump(t);
      final s = await play(t);
      s.push(lease());
      await t.pump();
      expect(find.byType(LeaseBadge), findsOneWidget);
      expect(find.text('Wait'), findsOneWidget);
      expect(find.text('Play anyway'), findsOneWidget);
      expect(find.text('Take over'), findsNothing);
    });

    testWidgets('Wait answers at once, and only once', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(lease());
      await t.pump();
      await t.tap(find.text('Wait'));
      await t.tap(find.text('Wait'), warnIfMissed: false);
      await t.pump();
      expect(s.answers, [const PlayAnswerDto.wait()]);
    });

    testWidgets('Play anyway confirms; Cancel sends nothing', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(lease());
      await t.pump();
      await t.tap(find.text('Play anyway'));
      await settle(t);
      expect(find.textContaining('Two devices will write'), findsOneWidget);
      await t.tap(find.text('Cancel'));
      await settle(t);
      expect(s.answers, isEmpty);
      await t.tap(find.text('Play anyway'));
      await settle(t);
      await t.tap(find.text('Play anyway').last);
      await settle(t);
      expect(s.answers, [const PlayAnswerDto.playAnyway()]);
    });

    testWidgets('Take over only when stale, with a confirmation', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(lease(stale: true));
      await t.pump();
      await t.tap(find.text('Take over'));
      await settle(t);
      expect(s.answers, isEmpty);
      await t.tap(find.text('Cancel'));
      await settle(t);
      expect(s.answers, isEmpty);
      await t.tap(find.text('Take over'));
      await settle(t);
      await t.tap(find.text('Take over').last);
      await settle(t);
      expect(s.answers, [const PlayAnswerDto.takeOver()]);
    });

    testWidgets('conflict: choose a head or play this device\'s copy', (
      t,
    ) async {
      await pump(t);
      final s = await play(t);
      s.push(conflictQ());
      await t.pump();
      await t.tap(find.text('Play this device\'s copy'));
      await t.pump();
      expect(s.answers, [const PlayAnswerDto.keep()]);
      s.push(conflictQ());
      await t.pump();
      await t.ensureVisible(find.text('Keep this one').first);
      await t.tap(find.text('Keep this one').first);
      await t.pump();
      expect(s.answers.last, const PlayAnswerDto.keep(version: 'h1'));
    });

    testWidgets('dismissing on a question sends Refuse once', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(lease());
      await t.pump();
      await dismiss(t);
      expect(find.text('Wait'), findsNothing);
      expect(s.answers, [const PlayAnswerDto.refuse()]);
    });

    testWidgets('dismissing while the emulator runs keeps the session', (
      t,
    ) async {
      await pump(t);
      final s = await play(t);
      s.push(const PlayUpdate.step(PlayStepDto.playing));
      await t.pump();
      await dismiss(t);
      expect(s.answers, isEmpty);
      expect(s.cancelled, isFalse);
      expect(c.activePlay, isNotNull);
      // The session still ends normally afterwards.
      s.push(done());
      await t.pump();
      expect(c.activePlay, isNull);
    });

    testWidgets('Done shows the upload result', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(done());
      await t.pump();
      expect(find.textContaining('Uploaded 2 files, 1.5 MB'), findsOneWidget);
      await t.tap(find.text('Done'));
      await settle(t);
      expect(find.text('Play Zelda'), findsNothing);
    });

    testWidgets('Done with nothing to upload says so', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(done(unchanged: true));
      await t.pump();
      expect(find.textContaining('nothing new to upload'), findsOneWidget);
    });

    testWidgets('Failed shows the text for its code', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(
        const PlayUpdate.failed(
          dto.ConnectionState.failed(code: 'backend_offline', message: 'x'),
        ),
      );
      await t.pump();
      expect(find.textContaining('storage'), findsWidgets);
      expect(find.text('x'), findsNothing);
      expect(c.activePlay, isNull);
    });
  });

  group('who can play', () {
    testWidgets('no Play for a game without a file', (t) async {
      await pump(t, launchable: false);
      expect(find.byTooltip('Play'), findsNothing);
    });

    testWidgets('no Play on Android, card or detail', (t) async {
      await pump(t, picker: FakeFolderPicker(needsApply: true));
      expect(find.byTooltip('Play'), findsNothing);
      await t.tap(find.byType(GameCard).first);
      await settle(t);
      expect(find.text('Play'), findsNothing);
      expect(find.text('Play as…'), findsNothing);
    });

    testWidgets('one player: Play; several: Play as… with a picker', (t) async {
      await pump(t);
      await t.tap(find.byType(GameCard).first);
      await settle(t);
      expect(find.text('Play'), findsOneWidget);
      expect(find.text('Play as…'), findsNothing);
    });

    testWidgets('several players: no implicit default', (t) async {
      await pump(t, players: ['Daniel', 'Ana']);
      await t.tap(find.byType(GameCard).first);
      await settle(t);
      expect(find.text('Play as…'), findsOneWidget);
      await t.tap(find.text('Play as…'));
      await settle(t);
      expect(link.plays, isEmpty);
      expect(find.text('Ana'), findsOneWidget);
      await t.tap(find.text('Ana'));
      await settle(t);
      expect(link.calls, contains('play Ana ryujinx botw'));
    });

    testWidgets('cancelling the picker starts nothing', (t) async {
      await pump(t, players: ['Daniel', 'Ana']);
      await t.tap(find.byTooltip('Play').first);
      await settle(t);
      await t.tapAt(const Offset(5, 5));
      await settle(t);
      expect(link.plays, isEmpty);
    });
  });

  group('one session at a time', () {
    testWidgets('another game is refused while one runs', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(const PlayUpdate.step(PlayStepDto.playing));
      await t.pump();
      await dismiss(t);
      await t.tap(find.byTooltip('Play').last);
      await settle(t);
      expect(link.plays, hasLength(1));
      expect(find.textContaining('Another game is already running'), findsOne);
    });

    testWidgets('the same game reopens the running session', (t) async {
      await pump(t);
      final s = await play(t);
      s.push(const PlayUpdate.step(PlayStepDto.playing));
      await t.pump();
      await dismiss(t);
      await t.tap(find.byTooltip('Play').first);
      await settle(t);
      expect(link.plays, hasLength(1));
      expect(find.textContaining('The emulator is running'), findsOneWidget);
    });
  });

  group('lease section', () {
    LeaseDto ours({bool live = false}) => LeaseDto(
      player: 'p0',
      emulator: 'ryujinx',
      game: 'botw',
      device: 'deck',
      renewedMs: ago(const Duration(hours: 3)),
      live: live,
      ours: true,
    );

    Future<void> detail(
      WidgetTester t,
      LeaseDto l, {
      bool android = false,
    }) async {
      await pump(
        t,
        picker: android ? FakeFolderPicker(needsApply: true) : null,
      );
      link.nextLeases = CallOk([l]);
      await t.tap(find.byType(GameCard).first);
      await settle(t);
    }

    testWidgets('Release only for our stale lease', (t) async {
      await detail(t, ours(live: true));
      expect(find.text('Release'), findsNothing);
    });

    testWidgets('Release confirms, then calls lease_release', (t) async {
      await detail(t, ours());
      link.nextLeaseRelease = const CallOk(1);
      await t.tap(find.text('Release'));
      await settle(t);
      expect(link.calls, isNot(contains('lease_release botw')));
      await t.tap(find.text('Cancel'));
      await settle(t);
      expect(link.calls, isNot(contains('lease_release botw')));
      await t.tap(find.text('Release'));
      await settle(t);
      await t.tap(find.text('Release').last);
      await settle(t);
      expect(link.calls, contains('lease_release botw'));
    });

    testWidgets('Android: lease and Release, no Play', (t) async {
      await detail(t, ours(), android: true);
      expect(find.text('Release'), findsOneWidget);
      expect(find.byType(LeaseBadge), findsOneWidget);
      expect(find.text('Play'), findsNothing);
    });
  });
}

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/game_hero.dart';
import 'package:lemusync/screens/games/game_detail.dart';

import '../screens/games/games_screen_test.dart' show entry;
import '../screens/harness.dart';
import '../support/fake_link.dart';
import '../support/fonts.dart';

/// Rebuilds by widget type while [body] runs (same idea as shell_perf_test).
Future<Map<Type, int>> _count(Future<void> Function() body) async {
  final counts = <Type, int>{};
  final previous = debugOnRebuildDirtyWidget;
  debugOnRebuildDirtyWidget = (element, builtOnce) {
    counts.update(element.widget.runtimeType, (n) => n + 1, ifAbsent: () => 1);
  };
  try {
    await body();
  } finally {
    debugOnRebuildDirtyWidget = previous;
  }
  return counts;
}

void main() {
  setUpAll(loadBrandFonts);

  testWidgets('game detail with art: opening and 200 Progress events', (
    t,
  ) async {
    t.view.physicalSize = const Size(1200, 900);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink()
      ..nextHistory = const CallOk(
        HistoryDto(name: 'Zelda', versions: [], backups: []),
      )
      ..nextLeases = const CallOk([]);
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.syncing, uploads: 1));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry(
              'botw',
              name: 'Zelda',
              streams: [0],
              art: File('test/fixtures/art/horizontal.png').absolute.path,
            ),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    final opening = await _count(() async {
      await t.pumpWidget(
        harness(
          c,
          const GameDetail(emulator: 'ryujinx', gameKey: 'botw'),
          width: 1200,
          height: 900,
        ),
      );
      await t.pump();
      await t.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 300)),
      );
      await t.pump();
    });
    // One build of the banner, one more when the shape probe answers.
    expect(opening[GameHero] ?? 0, lessThanOrEqualTo(2), reason: '$opening');
    final counts = await _count(() async {
      for (var i = 0; i < 200; i++) {
        link.emit(
          dto.LinkEvent.progress(
            dto.ProgressDto(
              player: 'p0',
              emulator: 'ryujinx',
              game: 'botw',
              phase: dto.PhaseDto.uploading,
              filesDone: i,
              filesTotal: 500,
              bytesDone: BigInt.from(i),
              bytesTotal: BigInt.from(500),
            ),
          ),
        );
        await t.pump();
      }
    });
    expect(counts[GameHero] ?? 0, lessThanOrEqualTo(1), reason: '$counts');
  });

  testWidgets('game detail with 50 versions builds 3 timeline rows', (t) async {
    t.view.physicalSize = const Size(1200, 3000);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink()
      ..nextHistory = CallOk(
        HistoryDto(
          name: 'Zelda',
          versions: [
            for (var i = 0; i < 50; i++)
              VersionDto(
                id: 'v$i',
                createdMs: BigInt.from(ago(Duration(hours: i + 1))),
                device: 'dev$i',
                files: 1,
                bytes: BigInt.from(1000),
                head: i == 0,
                tookOver: false,
              ),
          ],
          backups: const [],
        ),
      )
      ..nextLeases = const CallOk([]);
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry('botw', name: 'Zelda', streams: [0]),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(
      harness(
        c,
        const GameDetail(emulator: 'ryujinx', gameKey: 'botw'),
        width: 1200,
        height: 3000,
      ),
    );
    await t.pump();
    await t.pump();
    expect(find.textContaining('dev'), findsNWidgets(3));
    expect(find.text('Show more (48)'), findsOneWidget);
  });
}

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/art_model.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/tokens/size.g.dart';
import 'package:lemusync/screens/games/art_picker.dart';
import 'package:lemusync/screens/games/game_detail.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';
import 'games_screen_test.dart' show entry;

final horizontalPng = File('test/fixtures/art/horizontal.png').absolute.path;
final verticalPng = File('test/fixtures/art/vertical.png').absolute.path;

ArtListingDto listing({String? selected, bool? download = true}) =>
    ArtListingDto(
      selected: selected,
      download: download,
      items: [
        ArtItemDto(
          id: 'gametdb-cover',
          orientation: ArtOrientationDto.horizontal,
          width: 1280,
          height: 720,
          path: horizontalPng,
        ),
        ArtItemDto(
          id: 'libretro-box',
          orientation: ArtOrientationDto.vertical,
          width: 512,
          height: 640,
          path: verticalPng,
        ),
      ],
    );

CallFailed<T> failed<T>(String code, [String message = 'x']) =>
    CallFailed(dto.ConnectionState.failed(code: code, message: message));

/// Pumps a [GameDetail] and returns the link behind it. [chosen] is what the
/// fake file chooser answers.
Future<FakeDaemonLink> pumpDetail(
  WidgetTester t, {
  double width = 390,
  String? chosen,
  ArtListingDto? list,
  CallResult<ArtListingDto>? listResult,
}) async {
  t.view.physicalSize = Size(width, 900);
  t.view.devicePixelRatio = 1;
  addTearDown(t.view.reset);
  final link = FakeDaemonLink()
    ..nextHistory = const CallOk(
      HistoryDto(name: 'Zelda', versions: [], backups: []),
    )
    ..nextLeases = const CallOk([])
    ..nextArtFetch = const CallOk(
      ArtFetchDto(fetched: 0, missing: 0, failed: 0),
    )
    ..nextArtListing = listResult ?? CallOk(list ?? listing())
    ..nextArtChoose = const CallOk(null)
    ..nextArtImport = const CallOk(null);
  final c = AppController(link)..start();
  addTearDown(c.dispose);
  await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
  link.emit(
    dto.LinkEvent.games(
      dto.GamesDto(
        games: [entry('botw', name: 'Zelda')],
        recent: const [],
      ),
    ),
  );
  await t.pump();
  await t.pumpWidget(
    harness(
      c,
      GameDetail(
        emulator: 'ryujinx',
        gameKey: 'botw',
        clock: () => now,
        artChooser: () async => chosen,
      ),
      width: width,
      height: 900,
    ),
  );
  await t.pump();
  return link;
}

Future<void> openPicker(WidgetTester t) async {
  await t.tap(find.byTooltip('More options for Zelda'));
  await t.pumpAndSettle();
  await t.tap(find.text('Change banner…'));
  await t.pumpAndSettle();
}

void main() {
  setUpAll(loadBrandFonts);

  testWidgets('Change banner opens the picker and fetches then lists', (
    t,
  ) async {
    final link = await pumpDetail(t);
    await openPicker(t);
    expect(find.text('Change banner'), findsOneWidget);
    expect(link.calls.where((x) => x.startsWith('art_')), [
      'art_fetch ryujinx botw all',
      'art_listing ryujinx botw banner',
    ]);
  });

  testWidgets('candidates list horizontal first with sizes', (t) async {
    await pumpDetail(t);
    await openPicker(t);
    final h = t.getTopLeft(find.byKey(const ValueKey('art-gametdb-cover')));
    final v = t.getTopLeft(find.byKey(const ValueKey('art-libretro-box')));
    expect(h.dx < v.dx || h.dy < v.dy, isTrue);
    expect(find.text('1280 × 720 px'), findsOneWidget);
    expect(find.text('512 × 640 px'), findsOneWidget);
  });

  testWidgets('a candidate has a semantics label and a big tap target', (
    t,
  ) async {
    await pumpDetail(t, list: listing(selected: 'gametdb-cover'));
    await openPicker(t);
    expect(
      find.bySemanticsLabel('Horizontal, 1280 × 720 px, selected'),
      findsOneWidget,
    );
    expect(find.bySemanticsLabel('Vertical, 512 × 640 px'), findsOneWidget);
    final size = t.getSize(find.byKey(const ValueKey('art-libretro-box')));
    expect(size.height, greaterThanOrEqualTo(LsSize.target));
  });

  testWidgets('choosing a candidate calls artChoose and closes', (t) async {
    final link = await pumpDetail(t);
    await openPicker(t);
    await t.tap(find.byKey(const ValueKey('art-libretro-box')));
    await t.pumpAndSettle();
    expect(link.calls, contains('art_choose ryujinx botw libretro-box banner'));
    expect(find.text('Change banner'), findsNothing);
    // A change refreshes the games.
    expect(link.gamesCalls, 1);
  });

  testWidgets('upload goes through the chooser to artImport', (t) async {
    final link = await pumpDetail(t, chosen: '/tmp/mine.png');
    await openPicker(t);
    await t.tap(find.text('Upload image…'));
    await t.pumpAndSettle();
    expect(
      link.calls,
      contains('art_import ryujinx botw /tmp/mine.png banner'),
    );
    expect(find.text('Change banner'), findsNothing);
  });

  testWidgets('a cancelled chooser imports nothing', (t) async {
    final link = await pumpDetail(t);
    await openPicker(t);
    await t.tap(find.text('Upload image…'));
    await t.pumpAndSettle();
    expect(link.calls.where((x) => x.startsWith('art_import')), isEmpty);
    expect(find.text('Change banner'), findsOneWidget);
  });

  testWidgets('the upload hint is exact', (t) async {
    await pumpDetail(t);
    await openPicker(t);
    expect(
      find.text(
        'Recommended: 1280 × 720 (16:9) or larger, PNG, JPEG or WebP, '
        'under 2 MB. Up to 8 MB and 4096 px work. Other shapes are cropped '
        'to fit.',
      ),
      findsOneWidget,
    );
  });

  testWidgets('art_too_large and art_bad_image show their text', (t) async {
    final link = await pumpDetail(t, chosen: '/tmp/big.png');
    await openPicker(t);
    link.nextArtImport = failed<void>('art_too_large');
    await t.tap(find.text('Upload image…'));
    await t.pumpAndSettle();
    expect(find.textContaining('too big'), findsOneWidget);
    link.nextArtImport = failed<void>('art_bad_image');
    await t.tap(find.text('Upload image…'));
    await t.pumpAndSettle();
    expect(find.textContaining('not a PNG, JPEG or WebP'), findsOneWidget);
    expect(find.textContaining('too big'), findsNothing);
  });

  testWidgets('a listing failure shows its code text', (t) async {
    await pumpDetail(t, listResult: failed<ArtListingDto>('art_network'));
    await openPicker(t);
    expect(find.textContaining('Could not reach'), findsOneWidget);
  });

  testWidgets('an unknown code falls back to the generic text', (t) async {
    await pumpDetail(t, listResult: failed<ArtListingDto>('weird'));
    await openPicker(t);
    expect(find.text('Could not change the image.'), findsOneWidget);
  });

  testWidgets('card mode: Use automatic, no No banner button', (t) async {
    final link = FakeDaemonLink()
      ..nextArtFetch = const CallOk(
        ArtFetchDto(fetched: 0, missing: 0, failed: 0),
      )
      ..nextArtListing = CallOk(listing())
      ..nextArtChoose = const CallOk(null);
    final c = AppController(link)..start();
    addTearDown(c.dispose);
    await t.pumpWidget(
      harness(
        c,
        Scaffold(
          body: ArtPicker(
            emulator: 'ryujinx',
            gameKey: 'botw',
            chooser: () async => null,
          ),
        ),
        width: 390,
        height: 900,
      ),
    );
    await t.pumpAndSettle();
    expect(find.text('No banner'), findsNothing);
    expect(find.text('Same as card'), findsNothing);
    expect(find.text('Use automatic'), findsOneWidget);
  });

  testWidgets('Use automatic calls artChoose(null)', (t) async {
    final link = await pumpDetail(t, list: listing(selected: 'libretro-box'));
    await openPicker(t);
    await t.tap(find.text('Same as card'));
    await t.pumpAndSettle();
    expect(link.calls, contains('art_choose ryujinx botw - banner'));
  });

  testWidgets('download off still offers Upload and a Settings link', (
    t,
  ) async {
    final link = await pumpDetail(
      t,
      list: const ArtListingDto(download: false, items: []),
    );
    link.nextArtFetch = failed<ArtFetchDto>('art_download_off');
    await openPicker(t);
    expect(find.textContaining('downloads are off'), findsOneWidget);
    expect(find.text('Upload image…'), findsOneWidget);
    expect(find.text('Open Advanced settings'), findsOneWidget);
    // The off code is a note, not an error.
    expect(find.text('Could not change the image.'), findsNothing);
  });

  testWidgets('Cancel closes without a change', (t) async {
    final link = await pumpDetail(t);
    await openPicker(t);
    await t.tap(find.text('Cancel'));
    await t.pumpAndSettle();
    expect(find.text('Change banner'), findsNothing);
    expect(link.gamesCalls, 0);
    expect(link.calls.where((x) => x.startsWith('art_choose')), isEmpty);
  });

  for (final width in [390.0, 900.0]) {
    testWidgets('Esc closes the picker at $width', (t) async {
      await pumpDetail(t, width: width);
      await openPicker(t);
      expect(find.text('Change banner'), findsOneWidget);
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      await t.pumpAndSettle();
      expect(find.text('Change banner'), findsNothing);
    });
  }

  testWidgets('wide screens use a dialog, narrow ones a sheet', (t) async {
    await pumpDetail(t, width: 900);
    await openPicker(t);
    expect(find.byType(Dialog), findsOneWidget);
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await t.pumpAndSettle();
    await t.pumpWidget(const SizedBox());
    await pumpDetail(t, width: 390);
    await openPicker(t);
    expect(find.byType(Dialog), findsNothing);
    expect(find.byType(BottomSheet), findsOneWidget);
  });

  testWidgets('No banner calls artChoose(banner, none) and closes', (t) async {
    final link = await pumpDetail(t);
    await openPicker(t);
    await t.tap(find.text('No banner'));
    await t.pumpAndSettle();
    expect(link.calls, contains('art_choose ryujinx botw none banner'));
    expect(find.text('Change banner'), findsNothing);
    expect(link.gamesCalls, 1);
  });

  testWidgets('an older daemon (config_unknown_key) shows text, no change', (
    t,
  ) async {
    final link = await pumpDetail(t);
    await openPicker(t);
    link.nextArtChoose = failed<void>(
      'usage',
      'config_unknown_key:art.banner.ryujinx',
    );
    await t.tap(find.text('No banner'));
    await t.pumpAndSettle();
    expect(find.textContaining('update the LemuSync daemon'), findsOneWidget);
    expect(find.text('Change banner'), findsOneWidget);
    expect(link.gamesCalls, 0);
  });
}

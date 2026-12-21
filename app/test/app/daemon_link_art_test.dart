import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/art_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;

import '../support/fake_link.dart';

void main() {
  test('the art calls fail as values until a test scripts them', () async {
    final link = FakeDaemonLink();
    expect(await link.artFetch(), isA<CallFailed<ArtFetchDto>>());
    expect(
      await link.artListing('dolphin', 'k'),
      isA<CallFailed<ArtListingDto>>(),
    );
    expect(
      await link.artImport('dolphin', 'k', '/x.png'),
      isA<CallFailed<void>>(),
    );
    expect(await link.artChoose('dolphin', 'k', null), isA<CallFailed<void>>());
  });

  test('each art call is logged and answers the scripted value', () async {
    final link = FakeDaemonLink()
      ..nextArtFetch = const CallOk(
        ArtFetchDto(fetched: 2, missing: 1, failed: 0),
      )
      ..nextArtListing = const CallOk(
        ArtListingDto(
          selected: 'custom',
          download: true,
          items: [
            ArtItemDto(
              id: 'custom',
              orientation: ArtOrientationDto.horizontal,
              width: 640,
              height: 360,
              path: '/art/custom/dolphin/k.png',
            ),
          ],
        ),
      )
      ..nextArtImport = const CallOk(null)
      ..nextArtChoose = const CallOk(null);
    final fetched = await link.artFetch(
      emulator: 'dolphin',
      key: 'k',
      all: true,
    );
    expect((fetched as CallOk<ArtFetchDto>).value.fetched, 2);
    await link.artFetch();
    final listing = await link.artListing('dolphin', 'k');
    expect((listing as CallOk<ArtListingDto>).value.items.single.width, 640);
    await link.artImport('dolphin', 'k', '/x.png');
    await link.artChoose('dolphin', 'k', 'gametdb-cover');
    await link.artChoose('dolphin', 'k', null);
    expect(link.calls, [
      'art_fetch dolphin k all',
      'art_fetch - - auto',
      'art_listing dolphin k',
      'art_import dolphin k /x.png',
      'art_choose dolphin k gametdb-cover',
      'art_choose dolphin k -',
    ]);
  });

  test('the game model carries art', () {
    const g = dto.GameEntry(
      emulator: 'dolphin',
      key: 'k',
      launchable: true,
      art: '/art/cache/dolphin/k.png',
      path: '/g/k.iso',
      source: 'scan',
      aliases: ['K'],
      banner: '/art/banner/dolphin/k.png',
      streams: [],
    );
    expect(g.art, '/art/cache/dolphin/k.png');
    expect(g.path, '/g/k.iso');
    expect(g.source, 'scan');
    expect(g.aliases, ['K']);
    expect(g.banner, '/art/banner/dolphin/k.png');
    expect(
      const dto.GameEntry(
        emulator: 'e',
        key: 'k',
        launchable: true,
        aliases: [],
        streams: [],
      ).art,
      isNull,
    );
  });

  test('the fake link records the banner flag', () async {
    final link = FakeDaemonLink()
      ..nextArtListing = const CallOk(
        ArtListingDto(items: [], selected: null, download: null),
      )
      ..nextArtImport = const CallOk(null)
      ..nextArtChoose = const CallOk(null);
    await link.artListing('dolphin', 'k', banner: true);
    await link.artImport('dolphin', 'k', '/x.png', banner: true);
    await link.artChoose('dolphin', 'k', 'none', banner: true);
    expect(link.calls, [
      'art_listing dolphin k banner',
      'art_import dolphin k /x.png banner',
      'art_choose dolphin k none banner',
    ]);
  });
}

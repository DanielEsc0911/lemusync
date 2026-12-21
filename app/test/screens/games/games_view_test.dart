import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/status.dart';
import 'package:lemusync/screens/games/games_view.dart';

dto.GameEntry g(String key, {String? name, List<int?> synced = const []}) =>
    dto.GameEntry(
      emulator: 'e',
      key: key,
      name: name,
      launchable: true,
      aliases: const [],
      streams: [
        for (final s in synced)
          dto.PlayerStreamDto(
            player: 'p',
            lastVersionMs: s == null ? null : BigInt.from(s),
          ),
      ],
    );

List<String> keys(List<dto.GameEntry> l) => [for (final x in l) x.key];

LsStatus synced(dto.GameEntry _) => LsStatus.synced;

void main() {
  group('fold (spec vectors)', () {
    const vectors = {
      'Zelda': 'zelda',
      'Pokémon': 'pokemon',
      'ÑANDÚ': 'nandu',
      'Façade': 'facade',
      'Ågé': 'age',
      'ÜBER': 'uber',
      'Mario Kart 8': 'mario kart 8',
      'Çà Ïô': 'ca io',
    };
    vectors.forEach((i, o) => test(i, () => expect(fold(i), o)));
    test('other characters are only lowercased', () {
      expect(fold('Ø Ž'), 'ø ž');
    });
    test('every table letter, both cases, maps to its base', () {
      const table = {
        'a': 'áàâäãå',
        'e': 'éèêë',
        'i': 'íìîï',
        'o': 'óòôöõ',
        'u': 'úùûü',
        'n': 'ñ',
        'c': 'ç',
      };
      table.forEach((base, letters) {
        for (final ch in letters.split('')) {
          expect(fold(ch), base, reason: ch);
          expect(fold(ch.toUpperCase()), base, reason: ch.toUpperCase());
        }
      });
    });
    test('letters outside the table are unchanged but lowercased', () {
      expect(fold('ß-ø'), 'ß-ø');
      expect(fold('SS-Ø'), 'ss-ø');
    });
  });

  group('search', () {
    final games = [
      g('nandu'),
      g('k1', name: 'Pokémon Sapphire'),
      g('k2', name: 'Zelda'),
    ];
    List<String> q(String s) => keys(
      gamesView(games, query: s, sort: GamesSort.name, statusOf: synced),
    );
    test('empty query keeps all', () => expect(q(''), hasLength(3)));
    test('poke matches the accented name', () => expect(q('poke'), ['k1']));
    test('ÑAN matches the key', () => expect(q('ÑAN'), ['nandu']));
    test('no match is empty', () => expect(q('zzz'), isEmpty));
  });

  group('sort', () {
    test('config strings, unknown means attention', () {
      expect(GamesSort.parse('name'), GamesSort.name);
      expect(GamesSort.parse('synced'), GamesSort.synced);
      expect(GamesSort.parse('attention'), GamesSort.attention);
      expect(GamesSort.parse('bogus'), GamesSort.attention);
      expect(GamesSort.parse(null), GamesSort.attention);
      expect(GamesSort.synced.config, 'synced');
    });
    test('name: folded, then raw, then key', () {
      final l = [
        g('3', name: 'b'),
        g('2', name: 'Á'),
        g('1', name: 'a'),
        g('4', name: 'A'),
        g('0', name: 'A'),
      ];
      expect(
        keys(gamesView(l, query: '', sort: GamesSort.name, statusOf: synced)),
        ['0', '4', '1', '2', '3'],
      );
    });
    test('attention: error, attention, rest; each by name', () {
      final l = [g('a'), g('b'), g('c'), g('d'), g('e')];
      final st = {
        'a': LsStatus.synced,
        'b': LsStatus.attention,
        'c': LsStatus.error,
        'd': LsStatus.attention,
        'e': LsStatus.error,
      };
      expect(
        keys(
          gamesView(
            l,
            query: '',
            sort: GamesSort.attention,
            statusOf: (x) => st[x.key]!,
          ),
        ),
        ['c', 'e', 'b', 'd', 'a'],
      );
    });
    test('synced: newest first, never synced last, ties by name', () {
      final l = [
        g('never1', name: 'Never'),
        g('old', synced: [10, null]),
        g('newB', name: 'B', synced: [50]),
        g('newA', name: 'A', synced: [5, 50]),
        g('empty', name: 'Aaa', synced: [null]),
      ];
      expect(
        keys(gamesView(l, query: '', sort: GamesSort.synced, statusOf: synced)),
        ['newA', 'newB', 'old', 'empty', 'never1'],
      );
    });
  });
}

// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'setup_model.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$MapOutcomeDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is MapOutcomeDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'MapOutcomeDto()';
}


}

/// @nodoc
class $MapOutcomeDtoCopyWith<$Res>  {
$MapOutcomeDtoCopyWith(MapOutcomeDto _, $Res Function(MapOutcomeDto) __);
}


/// Adds pattern-matching-related methods to [MapOutcomeDto].
extension MapOutcomeDtoPatterns on MapOutcomeDto {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( MapOutcomeDto_Mapped value)?  mapped,TResult Function( MapOutcomeDto_NeedsChoice value)?  needsChoice,required TResult orElse(),}){
final _that = this;
switch (_that) {
case MapOutcomeDto_Mapped() when mapped != null:
return mapped(_that);case MapOutcomeDto_NeedsChoice() when needsChoice != null:
return needsChoice(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( MapOutcomeDto_Mapped value)  mapped,required TResult Function( MapOutcomeDto_NeedsChoice value)  needsChoice,}){
final _that = this;
switch (_that) {
case MapOutcomeDto_Mapped():
return mapped(_that);case MapOutcomeDto_NeedsChoice():
return needsChoice(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( MapOutcomeDto_Mapped value)?  mapped,TResult? Function( MapOutcomeDto_NeedsChoice value)?  needsChoice,}){
final _that = this;
switch (_that) {
case MapOutcomeDto_Mapped() when mapped != null:
return mapped(_that);case MapOutcomeDto_NeedsChoice() when needsChoice != null:
return needsChoice(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function()?  mapped,TResult Function( List<String> games)?  needsChoice,required TResult orElse(),}) {final _that = this;
switch (_that) {
case MapOutcomeDto_Mapped() when mapped != null:
return mapped();case MapOutcomeDto_NeedsChoice() when needsChoice != null:
return needsChoice(_that.games);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function()  mapped,required TResult Function( List<String> games)  needsChoice,}) {final _that = this;
switch (_that) {
case MapOutcomeDto_Mapped():
return mapped();case MapOutcomeDto_NeedsChoice():
return needsChoice(_that.games);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function()?  mapped,TResult? Function( List<String> games)?  needsChoice,}) {final _that = this;
switch (_that) {
case MapOutcomeDto_Mapped() when mapped != null:
return mapped();case MapOutcomeDto_NeedsChoice() when needsChoice != null:
return needsChoice(_that.games);case _:
  return null;

}
}

}

/// @nodoc


class MapOutcomeDto_Mapped extends MapOutcomeDto {
  const MapOutcomeDto_Mapped(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is MapOutcomeDto_Mapped);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'MapOutcomeDto.mapped()';
}


}




/// @nodoc


class MapOutcomeDto_NeedsChoice extends MapOutcomeDto {
  const MapOutcomeDto_NeedsChoice({required  List<String> games}): _games = games,super._();
  

 final  List<String> _games;
 List<String> get games {
  if (_games is EqualUnmodifiableListView) return _games;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_games);
}


/// Create a copy of MapOutcomeDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MapOutcomeDto_NeedsChoiceCopyWith<MapOutcomeDto_NeedsChoice> get copyWith => _$MapOutcomeDto_NeedsChoiceCopyWithImpl<MapOutcomeDto_NeedsChoice>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is MapOutcomeDto_NeedsChoice&&const DeepCollectionEquality().equals(other.games, _games));
}


@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_games));
}

@override
String toString() {
    return 'MapOutcomeDto.needsChoice(games: $games)';
}


}

/// @nodoc
abstract mixin class $MapOutcomeDto_NeedsChoiceCopyWith<$Res> implements $MapOutcomeDtoCopyWith<$Res> {
  factory $MapOutcomeDto_NeedsChoiceCopyWith(MapOutcomeDto_NeedsChoice value, $Res Function(MapOutcomeDto_NeedsChoice) _then) = _$MapOutcomeDto_NeedsChoiceCopyWithImpl;
@useResult
$Res call({
 List<String> games
});




}
/// @nodoc
class _$MapOutcomeDto_NeedsChoiceCopyWithImpl<$Res>
    implements $MapOutcomeDto_NeedsChoiceCopyWith<$Res> {
  _$MapOutcomeDto_NeedsChoiceCopyWithImpl(this._self, this._then);

  final MapOutcomeDto_NeedsChoice _self;
  final $Res Function(MapOutcomeDto_NeedsChoice) _then;

/// Create a copy of MapOutcomeDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? games = null,}) {
  return _then(MapOutcomeDto_NeedsChoice(
games: null == games ? _self._games : games // ignore: cast_nullable_to_non_nullable
as List<String>,
  ));
}


}

// dart format on

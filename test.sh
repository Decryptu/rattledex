#!/bin/bash
# Tests a rattledex binary: every sprite, regular and shiny, against the output that zigdex and
# goosedex give byte for byte, then lookups, flags and exit statuses.
#
# Usage: ./test.sh [binary]
set -uo pipefail

bin=${1:-out/rattledex}
cd "$(dirname "$0")"
failures=0

check() {
    if [ "$1" = 0 ]; then return; fi
    echo "FAIL: $2"
    failures=$((failures + 1))
}

hash_of() { sha256sum | cut -d' ' -f1; }

# Every species, then every form, in Pokedex order.
slugs=$(python3 -c '
import json
d = json.load(open("assets/pokemon.json"))
print("\n".join([p["slug"] for p in d] + [p["slug"] + "-" + f for p in d for f in p.get("forms", [])]))')
[ "$(echo "$slugs" | wc -l | tr -d " ")" = 1472 ]; check $? "1472 entries"

regular=$(echo "$slugs" | xargs "$bin" | hash_of)
[ "$regular" = eacce0dd7c1ad857c9767d68efce1f355a2dbab328312e7ff267dcb401eca77f ]; check $? "every regular sprite"
shiny=$(echo "$slugs" | xargs "$bin" --shiny | hash_of)
[ "$shiny" = 7a1fb1d05697f20af06e08213e3bc78058846eaeac77d24af05209232799adee ]; check $? "every shiny sprite"

same() { cmp -s <("$bin" "$1") <("$bin" "$2"); check $? "$1 and $2 are the same Pokemon"; }
same 25 pikachu
same 25 PIKACHU
same 000025 pikachu
same "Charizard (Mega X)" charizard-mega-x
same "Mr. Mime" mr-mime
same Flabébé flabebe
same FLABÉBÉ flabebe
same "Farfetch'd" farfetchd
same "FARFETCH’D" farfetchd
same 1025 pecharunt

"$bin" pikachu | head -2 | cmp -s - <(printf 'Pikachu\n     \e[38;2;0;0;0m▄\e[48;2;65;65;65m▀\e[48;2;0;0;0m▀\e[49m         ▄▄  \e[0m\n')
check $? "pikachu's first line"
[ "$("$bin" pikachu --hide-name | head -c 1)" = " " ]; check $? "--hide-name"
"$bin" pikachu -s | cmp -s - <("$bin" pikachu --shiny); check $? "-s is --shiny"
! "$bin" pikachu | cmp -s - <("$bin" pikachu --shiny); check $? "shiny differs"

for missing in 0 1026 2_5 99999999999999999999999 definitely-not-a-pokemon \
               xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx; do
    err=$("$bin" "$missing" 2>&1 >/dev/null)
    status=$?
    [ "$status" = 1 ] && [ "$err" = "Pokemon '$missing' not found." ]; check $? "$missing is not found"
done
for option in --shinny -sr --version; do
    err=$("$bin" pikachu "$option" 2>&1 >/dev/null)
    status=$?
    [ "$status" = 1 ] && [ "$err" = "Unknown option '$option'. Try 'rattledex --help'." ]; check $? "$option is unknown"
    [ -z "$("$bin" pikachu "$option" 2>/dev/null)" ]; check $? "$option prints no sprite"
done
err=$("$bin" random pikachu 2>&1 >/dev/null)
[ $? = 1 ] && [ "$err" = "'random' can't be combined with a Pokemon name." ]; check $? "random with a name"
"$bin" --help --shinny | grep -q '^Usage: '; check $? "--help wins"
# A miss still prints the others, in order, and fails.
out=$("$bin" bulbasaur nope squirtle 2>/dev/null)
[ $? = 1 ] && [ "$(echo "$out" | grep -c '^[A-Z]')" = 2 ]; check $? "a miss among hits"

"$bin" --help | head -1 | grep -q '^rattledex - '; check $? "--help"
"$bin" | head -1 | grep -q '^rattledex - '; check $? "no arguments prints usage"
for _ in 1 2 3 4 5; do
    "$bin" random | head -1 | grep -q '^[A-Z]'; check $? "random prints a name"
    [ "$("$bin" --random --hide-name | tail -c 5 | od -An -c | tr -d ' ')" = '033[0m\n' ]; check $? "random ends reset"
done
[ "$("$bin" -r | head -1)" != "" ]; check $? "-r"
if [ -w /dev/full ]; then
    "$bin" pikachu > /dev/full 2>/dev/null; [ $? = 1 ]; check $? "a full disk is an error"
fi

if [ "$failures" -gt 0 ]; then
    echo "$failures test(s) failed"
    exit 1
fi
echo "all tests passed"

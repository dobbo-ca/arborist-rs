#include "base.dm"
#define MAX(a, b) ((a) > (b) ? (a) : (b))
#ifdef DEBUG
#warn debugging
#else
#undef TRACE
#endif

var/global/list/registry = list()

/datum/thing
	var/name = "thing"
	var/const/limit = 0x10
	var/tmp/atom/owner
	var/values[10]

	New(loc, amount = 1)
		..()
		src.name = "[name] #[amount] \[literal] \
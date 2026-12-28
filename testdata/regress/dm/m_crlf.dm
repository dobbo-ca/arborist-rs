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
continued"

	proc/total(list/items as null|anything)
		var/sum = 0
		for(var/obj/item/I in items)
			sum += I.weight
		for(var/i = 1 to 10 step 2)
			sum++
		for(var/j = 1, j <= 3, j++)
			continue
		while(sum > 100)
			sum >>= 1
		do
			sum--
		while(sum > 50)
		switch(sum)
			if(0)
				return
			if(1 to 5, 9)
				sum = -1
			else
				spawn(10)
					world << "done: [sum]"
		var/icon/ic = 'icons/a.dmi'
		var/raw = @"C:\path\[no]"
		var/doc = {"multi
line [sum] "quoted" text"}
		var/s = @{"raw
braced"}
		if(isnull(owner) || !ismob(owner)) sleep(1)
		else if(sum && owner?.name)
			del owner
		try
			throw EXCEPTION("x")
		catch(var/exception/e)
			world.log << e
		sum = sum > 0 ? sum : null
		return new /datum/thing(src, sum)

/datum/thing/proc/helper()
	set name = "Help"
	set src in oview(1)
	. = ..()
	// comment
	/* block
	comment */
	return

/obj/item/verb/use()
	usr.client << browse("<b>[src]</b>", "window=x")
	goto done
	done:
	return 1

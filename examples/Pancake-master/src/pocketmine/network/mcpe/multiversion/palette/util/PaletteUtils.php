<?php

declare(strict_types=1);

namespace pocketmine\network\mcpe\multiversion\palette\util;

use pocketmine\nbt\tag\CompoundTag;
use function mt_srand;
use function getmypid;

final class PaletteUtils{

    /**
	 * Randomizes the order of the runtimeID table to prevent plugins relying on them.
	 * Plugins shouldn't use this stuff anyway, but plugin devs have an irritating habit of ignoring what they
	 * aren't supposed to do, so we have to deliberately break it to make them stop.
	 *
	 * @param CompoundTag[] $table
	 *
	 * @return CompoundTag[]
	 */
	public static function randomizeTable(array $table) : array{
		$postSeed = mt_rand(); //save a seed to set afterwards, to avoid poor quality randoms
		mt_srand(getmypid()); //Use a seed which is the same on all threads. This isn't a secure seed, but we don't care.
		shuffle($table);
		mt_srand($postSeed); //restore a good quality seed that isn't dependent on PID
		return $table;
	}
}
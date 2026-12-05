<?php

/**
 * 
 * 
 *  ___               _     _____                       
 * |  _ \            ( )_ _(_   _)                      
 * | (_) )  _     _  |  _)_) | |    __    _ _  ___ ___  
 * |    / / _ \ / _ \| | | | | |  / __ \/ _  )  _   _  \
 * | |\ \( (_) ) (_) ) |_| | | | (  ___/ (_| | ( ) ( ) |
 * (_) (_)\___/ \___/ \__)_) (_)  \____)\__ _)_) (_) (_)                                 
 * 
 * This program is private software. No license required.
 * Publication of this program is forbidden and will be punished.
 * 
 * @author RootiTeam
 * @link https://github.com/RootiTeam
 * @author David Minaev
 * @link https://github.com/ddosnikgit
 * 
 * 
 */

declare(strict_types=1);

namespace pocketmine\level\generator;

use pocketmine\level\Level;
use pocketmine\scheduler\async\AsyncTask;

class GeneratorUnregisterTask extends AsyncTask{

	public function __construct(
		private readonly int $levelId
	) {}

	public function onRun(){
		ThreadLocalGeneratorContext::unregister($this->levelId);
	}
}
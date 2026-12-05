<?php

/*
 *
 *                            __  __ _
 *     /\                    |  \/  (_)
 *    /  \   __ _ _   _  __ _| \  / |_ _ __   ___
 *   / /\ \ / _` | | | |/ _` | |\/| | | '_ \ / _ \
 *  / ____ \ (_| | |_| | (_| | |  | | | | | |  __/
 * /_/    \_\__, |\__,_|\__,_|_|  |_|_|_| |_|\___|
 *             | |
 *             |_|
 *
 * This program is private software. No license required.
 * Publication of this program is forbidden and will be punished.
 *
 * @author GreenWix Project
 * @link https://www.greenwix.fun
 *
 *
*/

declare(strict_types=1);

namespace pocketmine\network\bedrock\adapter\v408\protocol;

#include <rules/DataPacket.h>


use pocketmine\network\bedrock\adapter\v408\Protocol408Adapter;

class LoginPacket extends \pocketmine\network\bedrock\adapter\v407\protocol\LoginPacket{

	public function mayHaveUnreadBytes() : bool{
		return $this->protocol !== null and $this->protocol !== Protocol408Adapter::PROTOCOL_VERSION;
	}

	public function decodePayload(){
		$this->protocol = $this->getInt();
		if($this->protocol === Protocol408Adapter::PROTOCOL_VERSION){
			$this->decodeConnectionRequest();
		}
	}
}
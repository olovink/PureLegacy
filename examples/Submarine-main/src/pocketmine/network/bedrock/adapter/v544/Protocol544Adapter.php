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

namespace pocketmine\network\bedrock\adapter\v544;

use pocketmine\network\bedrock\adapter\v544\protocol\LoginPacket as LoginPacket544;
use pocketmine\network\bedrock\adapter\v544\protocol\ProtocolInfo as ProtocolInfo544;
use pocketmine\network\bedrock\adapter\v545\Protocol545Adapter;
use pocketmine\network\bedrock\protocol\DataPacket;
use pocketmine\utils\Binary;

class Protocol544Adapter extends Protocol545Adapter{
	public const PROTOCOL_VERSION = 544;

	public function processClientToServer(string $buf) : ?DataPacket{
		$offset = 0;
		$pid = Binary::readUnsignedVarInt($buf, $offset);

		if($pid === ProtocolInfo544::LOGIN_PACKET){
			return new LoginPacket544($buf);
		}

		return parent::processClientToServer($buf);
	}

	public function getProtocolVersion() : int{
		return self::PROTOCOL_VERSION;
	}
}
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

namespace pocketmine\network\bedrock\adapter\v408;

use pocketmine\network\bedrock\adapter\v407\protocol\ProtocolInfo;
use pocketmine\network\bedrock\adapter\v407\Protocol407Adapter;
use pocketmine\network\bedrock\adapter\v408\protocol\LoginPacket as LoginPacket408;
use pocketmine\network\bedrock\protocol\DataPacket;
use pocketmine\utils\Binary;

class Protocol408Adapter extends Protocol407Adapter{

	public const PROTOCOL_VERSION = 408;

	public function processClientToServer(string $buf) : ?DataPacket{
		$offset = 0;
		$pid = Binary::readUnsignedVarInt($buf, $offset);
		if($pid === ProtocolInfo::LOGIN_PACKET){
			return new LoginPacket408($buf);
		}

		return parent::processClientToServer($buf);
	}

	public function getProtocolVersion() : int{
		return self::PROTOCOL_VERSION;
	}
}
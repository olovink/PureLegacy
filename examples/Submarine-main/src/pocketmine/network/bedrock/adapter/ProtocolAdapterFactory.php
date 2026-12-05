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

namespace pocketmine\network\bedrock\adapter;

use InvalidArgumentException;
use pocketmine\network\bedrock\adapter\v407\Protocol407Adapter;
use pocketmine\network\bedrock\adapter\v408\Protocol408Adapter;
use pocketmine\network\bedrock\adapter\v419\Protocol419Adapter;
use pocketmine\network\bedrock\adapter\v422\Protocol422Adapter;
use pocketmine\network\bedrock\adapter\v428\Protocol428Adapter;
use pocketmine\network\bedrock\adapter\v431\Protocol431Adapter;
use pocketmine\network\bedrock\adapter\v440\Protocol440Adapter;
use pocketmine\network\bedrock\adapter\v448\Protocol448Adapter;
use pocketmine\network\bedrock\adapter\v465\Protocol465Adapter;
use pocketmine\network\bedrock\adapter\v471\Protocol471Adapter;
use pocketmine\network\bedrock\adapter\v475\Protocol475Adapter;
use pocketmine\network\bedrock\adapter\v486\Protocol486Adapter;
use pocketmine\network\bedrock\adapter\v503\Protocol503Adapter;
use pocketmine\network\bedrock\adapter\v527\Protocol527Adapter;
use pocketmine\network\bedrock\adapter\v534\Protocol534Adapter;
use pocketmine\network\bedrock\adapter\v544\Protocol544Adapter;
use pocketmine\network\bedrock\adapter\v545\Protocol545Adapter;
use pocketmine\network\bedrock\adapter\v554\Protocol554Adapter;
use pocketmine\network\bedrock\adapter\v557\Protocol557Adapter;
use pocketmine\network\bedrock\adapter\v560\Protocol560Adapter;
use pocketmine\network\bedrock\adapter\v567\Protocol567Adapter;
use pocketmine\network\bedrock\adapter\v568\Protocol568Adapter;
use pocketmine\network\bedrock\adapter\v575\Protocol575Adapter;
use pocketmine\network\bedrock\adapter\v582\Protocol582Adapter;
use pocketmine\network\bedrock\adapter\v589\Protocol589Adapter;
use pocketmine\network\bedrock\adapter\v594\Protocol594Adapter;
use pocketmine\network\bedrock\adapter\v618\Protocol618Adapter;
use pocketmine\network\bedrock\adapter\v622\Protocol622Adapter;
use pocketmine\Server;
use pocketmine\network\bedrock\protocol\ProtocolInfo;

final class ProtocolAdapterFactory{

	public const PROTOCOL_ADAPTERS = [
		407 => Protocol407Adapter::class,
		408 => Protocol408Adapter::class,
		419 => Protocol419Adapter::class,
		422 => Protocol422Adapter::class,
		428 => Protocol428Adapter::class,
		431 => Protocol431Adapter::class,
		440 => Protocol440Adapter::class,
		448 => Protocol448Adapter::class,
		465 => Protocol465Adapter::class,
		471 => Protocol471Adapter::class,
		475 => Protocol475Adapter::class,
		486 => Protocol486Adapter::class,
		503 => Protocol503Adapter::class,
		527 => Protocol527Adapter::class,
		534 => Protocol534Adapter::class,
		544 => Protocol544Adapter::class,
		545 => Protocol545Adapter::class,
		554 => Protocol554Adapter::class,
		557 => Protocol557Adapter::class,
		560 => Protocol560Adapter::class,
		567 => Protocol567Adapter::class,
		568 => Protocol568Adapter::class,
		575 => Protocol575Adapter::class,
		582 => Protocol582Adapter::class,
		589 => Protocol589Adapter::class,
		594 => Protocol594Adapter::class,
		618 => Protocol618Adapter::class,
		622 => Protocol622Adapter::class,
	];

	public const RAKNET_PROTOCOLS = [8, 9, 10, 11];

	/** @var ProtocolAdapter[] */
	protected static $protocolAdapters;

	public static function lazyInit() : void{
		if(self::$protocolAdapters === null){
			self::init();
		}
	}

	public static function init() : void{
		self::$protocolAdapters = [];
		$server = Server::getInstance();

		if ($server === NULL || !Server::getInstance()->getAdvancedProperty("server.fast-boot", false)) {
			self::initAdapters();
		}
	}

	private static function initAdapters() : void{
		foreach (self::PROTOCOL_ADAPTERS as $_ => $adapter) {
			self::register(new $adapter());
		}
	}

	/**
	 * @param ProtocolAdapter $adapter
	 */
	public static function register(ProtocolAdapter $adapter) : void{
		if($adapter->getProtocolVersion() === ProtocolInfo::CURRENT_PROTOCOL){
			throw new InvalidArgumentException("Can't register an adapter for current protocol version");
		}
		if(isset(self::$protocolAdapters[$adapter->getProtocolVersion()])){
			throw new InvalidArgumentException("Can't override protocol adapter with version {$adapter->getProtocolVersion()}");
		}
		self::$protocolAdapters[$adapter->getProtocolVersion()] = $adapter;
	}

	/**
	 * @param int $protocolVersion
	 *
	 * @return ProtocolAdapter|null
	 */
	public static function get(int $protocolVersion) : ?ProtocolAdapter{
		$adapter = self::$protocolAdapters[$protocolVersion] ?? null;
		if ($adapter === NULL && isset(self::PROTOCOL_ADAPTERS[$protocolVersion])) {
			self::register($adapter = new (self::PROTOCOL_ADAPTERS[$protocolVersion]));
		}
		return $adapter;
	}

	/**
	 * @return ProtocolAdapter[]
	 */
	public static function getAll() : array{
		return self::$protocolAdapters;
	}

	private function __construct(){
		// oof
	}
}
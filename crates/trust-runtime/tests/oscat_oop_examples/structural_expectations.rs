const STRUCTURAL_EXPECTATIONS: &[(&str, &[&str])] = &[
    (
        "multi_product_batch_reactor",
        &[
            "INTERFACE IBatchSequencer",
            "FUNCTION_BLOCK RecipeSequencer IMPLEMENTS IBatchSequencer",
            "FUNCTION_BLOCK AcidSequencer EXTENDS RecipeSequencer",
            "FUNCTION_BLOCK PolymerSequencer EXTENDS RecipeSequencer",
            "FUNCTION_BLOCK BaseWashSequencer EXTENDS RecipeSequencer",
            "METHOD PUBLIC Build : IBatchSequencer",
            "ActiveSequencer : IBatchSequencer",
        ],
    ),
    (
        "hvac_air_handling_unit",
        &[
            "INTERFACE IAhuStrategy",
            "FUNCTION_BLOCK EcoStrategy IMPLEMENTS IAhuStrategy",
            "FUNCTION_BLOCK ComfortStrategy IMPLEMENTS IAhuStrategy",
            "FUNCTION_BLOCK FrostProtectStrategy IMPLEMENTS IAhuStrategy",
            "ActiveStrategy : IAhuStrategy",
        ],
    ),
    (
        "water_booster_pump_station",
        &[
            "INTERFACE IPump",
            "FUNCTION_BLOCK PumpDrive IMPLEMENTS IPump",
            "FUNCTION_BLOCK LeadLagMediator",
            "Pumps : ARRAY[1..3] OF IPump",
            "INTERFACE IAlarmSubscriber",
            "FUNCTION_BLOCK AlarmBus",
            "HistorianAlarmSubscriber IMPLEMENTS IAlarmSubscriber",
            "MqttAlarmSubscriber IMPLEMENTS IAlarmSubscriber",
        ],
    ),
    (
        "tank_farm_transfer_skid",
        &[
            "INTERFACE IPlantNode",
            "FUNCTION_BLOCK TankNode IMPLEMENTS IPlantNode",
            "FUNCTION_BLOCK AreaNode IMPLEMENTS IPlantNode",
            "FUNCTION_BLOCK FarmNode IMPLEMENTS IPlantNode",
            "METHOD PUBLIC GetChild : IPlantNode",
            "Area : IPlantNode",
            "Tank : IPlantNode",
        ],
    ),
    (
        "refinery_temperature_conditioning",
        &[
            "INTERFACE ISignalSource",
            "FUNCTION_BLOCK RawAnalogInput IMPLEMENTS ISignalSource",
            "FUNCTION_BLOCK VotingDecorator IMPLEMENTS ISignalSource",
            "FUNCTION_BLOCK RangeClampDecorator IMPLEMENTS ISignalSource",
            "FUNCTION_BLOCK SpikeRejectDecorator IMPLEMENTS ISignalSource",
            "FUNCTION_BLOCK Pt1SignalDecorator IMPLEMENTS ISignalSource",
            "Conditioned : ISignalSource",
            "Clamped.Wrap(InnerSource := Voted",
            "SpikeRejected.Wrap(InnerSource := Clamped",
            "Filtered.Wrap(InnerSource := SpikeRejected",
        ],
    ),
    (
        "boiler_room_heating_plant",
        &[
            "TYPE BoilerStationStatus",
            "INTERFACE IBoilerAlarmSubscriber",
            "FUNCTION_BLOCK BoilerStation IMPLEMENTS IComponent",
            "METHOD PUBLIC Start",
            "METHOD PUBLIC Stop",
            "METHOD PUBLIC StationSnapshot : BoilerStationStatus",
            "FUNCTION_BLOCK BoilerAlarmBus",
            "METHOD PUBLIC Subscribe",
            "METHOD PUBLIC Publish",
            "HistorianAlarmSubscriber IMPLEMENTS IBoilerAlarmSubscriber",
            "MqttAlarmSubscriber IMPLEMENTS IBoilerAlarmSubscriber",
            "AlarmBus.Subscribe(Sub := Historian)",
            "AlarmBus.Subscribe(Sub := MqttPublisher)",
        ],
    ),
    (
        "pasteurizer_quality_chain",
        &[
            "INTERFACE IQualityAlarmHandler",
            "FUNCTION_BLOCK BasePasteurizerTemplate",
            "METHOD PUBLIC RunTemplate : PasteurizerResult",
            "FUNCTION_BLOCK MilkPasteurizer EXTENDS BasePasteurizerTemplate",
            "FUNCTION_BLOCK CreamPasteurizer EXTENDS BasePasteurizerTemplate",
            "FUNCTION_BLOCK LocalRecoveryHandler IMPLEMENTS IQualityAlarmHandler",
            "FUNCTION_BLOCK OperatorAcknowledgeHandler IMPLEMENTS IQualityAlarmHandler",
            "FUNCTION_BLOCK SupervisorEscalateHandler IMPLEMENTS IQualityAlarmHandler",
            "FUNCTION_BLOCK BatchAbortHandler IMPLEMENTS IQualityAlarmHandler",
            "Local.SetNext(NextHandler := Operator)",
            "Operator.SetNext(NextHandler := Supervisor)",
            "Supervisor.SetNext(NextHandler := Abort)",
            "AlarmChain : IQualityAlarmHandler",
        ],
    ),
    (
        "cip_wash_state",
        &[
            "INTERFACE ICipState",
            "FUNCTION_BLOCK IdleState IMPLEMENTS ICipState",
            "FUNCTION_BLOCK PreRinseState IMPLEMENTS ICipState",
            "FUNCTION_BLOCK CausticWashState IMPLEMENTS ICipState",
            "FUNCTION_BLOCK FinalRinseState IMPLEMENTS ICipState",
            "FUNCTION_BLOCK CipController",
            "Current : ICipState",
            "METHOD PUBLIC ResolveState : ICipState",
            "NextId := Current.OnExecute",
            "Current.OnExit()",
            "Current.OnEnter()",
        ],
    ),
    (
        "chemical_dosing_command",
        &[
            "TYPE DosingMemento",
            "INTERFACE IDosingCommand",
            "FUNCTION_BLOCK ChlorineDoseCommand IMPLEMENTS IDosingCommand",
            "FUNCTION_BLOCK AlumDoseCommand IMPLEMENTS IDosingCommand",
            "FUNCTION_BLOCK AntiScalantDoseCommand IMPLEMENTS IDosingCommand",
            "Pending : IDosingCommand",
            "METHOD PUBLIC Enqueue : BOOL",
            "METHOD PUBLIC ExecuteNext : BOOL",
            "METHOD PUBLIC CaptureMemento : DosingMemento",
            "LastMemento := Pending.CaptureMemento",
            "AuditLog : DwordFifo32",
        ],
    ),
    (
        "mixed_vendor_vfd_adapter",
        &[
            "INTERFACE IMotorDrive EXTENDS IComponent",
            "FUNCTION_BLOCK VendorDriveAdapter IMPLEMENTS IMotorDrive",
            "FUNCTION_BLOCK AbbAcs580Adapter EXTENDS VendorDriveAdapter",
            "FUNCTION_BLOCK DanfossFc302Adapter EXTENDS VendorDriveAdapter",
            "FUNCTION_BLOCK SiemensG120Adapter EXTENDS VendorDriveAdapter",
            "Drive1 : IMotorDrive",
            "Drive2 : IMotorDrive",
            "Drive3 : IMotorDrive",
            "METHOD PRIVATE ApplyDrive",
            "Drive.Command(SpeedReferenceHz := SpeedHz",
            "Drive.HasFault",
            "Drive.FaultCode",
        ],
    ),
    (
        "cold_storage_plant",
        &[
            "INTERFACE IColdNode",
            "FUNCTION_BLOCK RoomNode IMPLEMENTS IColdNode",
            "FUNCTION_BLOCK RoomCluster IMPLEMENTS IColdNode",
            "METHOD GetChild : IColdNode",
            "INTERFACE IColdAlarmSubscriber",
            "FUNCTION_BLOCK EnergyLossSubscriber IMPLEMENTS IColdAlarmSubscriber",
            "FUNCTION_BLOCK MaintenanceStackSubscriber IMPLEMENTS IColdAlarmSubscriber",
            "FUNCTION_BLOCK MqttColdAlarmSubscriber IMPLEMENTS IColdAlarmSubscriber",
            "FUNCTION_BLOCK ColdAlarmBus",
            "FUNCTION_BLOCK CompressorRackMediator",
            "AlarmBus.Subscribe",
            "Rack.Allocate",
        ],
    ),
    (
        "booster_commissioning_decorator",
        &[
            "INTERFACE ISignalSource",
            "FUNCTION_BLOCK RealPressureSource IMPLEMENTS ISignalSource",
            "FUNCTION_BLOCK SimulatedPressureDecorator IMPLEMENTS ISignalSource",
            "RealSourceRef : ISignalSource",
            "SineGen : SineSignalGenerator",
            "INTERFACE IPump",
            "FUNCTION_BLOCK RealPumpDrive IMPLEMENTS IPump",
            "FUNCTION_BLOCK CommissioningOutputDriver IMPLEMENTS IPump",
            "RealPump : IPump",
            "Pressure : ISignalSource",
            "Pump : IPump",
        ],
    ),
    (
        "pharma_filling_builder_state",
        &[
            "FUNCTION_BLOCK FillRecipeBuilder",
            "METHOD PUBLIC SetVolume : FillRecipeBuilder",
            "METHOD PUBLIC SetPumpSpeed : FillRecipeBuilder",
            "METHOD PUBLIC Build : FillRecipe",
            "INTERFACE IFillingState",
            "FUNCTION_BLOCK IdleFillState IMPLEMENTS IFillingState",
            "FUNCTION_BLOCK FillState IMPLEMENTS IFillingState",
            "FUNCTION_BLOCK CheckWeightState IMPLEMENTS IFillingState",
            "Current : IFillingState",
            "METHOD PUBLIC ResolveState : IFillingState",
        ],
    ),
    (
        "robotic_palletizer_command_state",
        &[
            "INTERFACE IRobotCommand",
            "FUNCTION_BLOCK PickCommand IMPLEMENTS IRobotCommand",
            "FUNCTION_BLOCK PlaceCommand IMPLEMENTS IRobotCommand",
            "FUNCTION_BLOCK IndexPalletCommand IMPLEMENTS IRobotCommand",
            "FUNCTION_BLOCK RejectBoxCommand IMPLEMENTS IRobotCommand",
            "INTERFACE IPalletizerState",
            "FUNCTION_BLOCK PickState IMPLEMENTS IPalletizerState",
            "FUNCTION_BLOCK PlaceState IMPLEMENTS IPalletizerState",
            "Current : IPalletizerState",
            "CurrentCommand : IRobotCommand",
            "METHOD PUBLIC CommandForState : IRobotCommand",
        ],
    ),
    (
        "silo_loading_composite_mediator",
        &[
            "INTERFACE ISiloNode",
            "FUNCTION_BLOCK SiloNode IMPLEMENTS ISiloNode",
            "FUNCTION_BLOCK SiloFarm IMPLEMENTS ISiloNode",
            "METHOD GetChild : ISiloNode",
            "FUNCTION_BLOCK TransferPathMediator",
            "ActiveSilo : ISiloNode",
            "Candidate : ISiloNode",
            "Candidate := Farm.GetChild",
            "Mediator.Grant",
        ],
    ),
    (
        "tunnel_oven_strategy_observer",
        &[
            "INTERFACE IOvenProfile",
            "FUNCTION_BLOCK BreadProfile IMPLEMENTS IOvenProfile",
            "FUNCTION_BLOCK PizzaProfile IMPLEMENTS IOvenProfile",
            "ActiveProfile : IOvenProfile",
            "ActiveProfile.Setpoint",
            "INTERFACE IOvenEventSubscriber",
            "FUNCTION_BLOCK OvenHistorianSubscriber IMPLEMENTS IOvenEventSubscriber",
            "FUNCTION_BLOCK OvenMqttSubscriber IMPLEMENTS IOvenEventSubscriber",
            "FUNCTION_BLOCK OvenEventBus",
            "Bus.Subscribe",
            "Bus.Publish",
        ],
    ),
    (
        "crane_hoist_adapter_state",
        &[
            "INTERFACE IHoistDrive",
            "FUNCTION_BLOCK AbbHoistAdapter IMPLEMENTS IHoistDrive",
            "FUNCTION_BLOCK SiemensTravelAdapter IMPLEMENTS IHoistDrive",
            "HoistDrive : IHoistDrive",
            "TravelDrive : IHoistDrive",
            "INTERFACE ICraneState",
            "FUNCTION_BLOCK ParkedState IMPLEMENTS ICraneState",
            "FUNCTION_BLOCK LiftingState IMPLEMENTS ICraneState",
            "FUNCTION_BLOCK TravellingState IMPLEMENTS ICraneState",
            "Current : ICraneState",
            "METHOD PUBLIC ResolveState : ICraneState",
        ],
    ),
    (
        "filter_backwash_template",
        &[
            "FUNCTION_BLOCK BaseBackwashTemplate",
            "METHOD PUBLIC RunTemplate : BackwashResult",
            "METHOD PUBLIC RequiredBackwashSeconds : INT",
            "METHOD PUBLIC RinseTurbidityLimit : REAL",
            "FUNCTION_BLOCK SandFilterBackwash EXTENDS BaseBackwashTemplate",
            "FUNCTION_BLOCK CarbonFilterBackwash EXTENDS BaseBackwashTemplate",
            "Sand.RunTemplate",
            "Carbon.RunTemplate",
        ],
    ),
    (
        "tunnel_washer_chain",
        &[
            "INTERFACE IWasherQualityHandler",
            "FUNCTION_BLOCK ReleaseBatchHandler IMPLEMENTS IWasherQualityHandler",
            "FUNCTION_BLOCK AutoDoseHandler IMPLEMENTS IWasherQualityHandler",
            "FUNCTION_BLOCK ExtendRinseHandler IMPLEMENTS IWasherQualityHandler",
            "FUNCTION_BLOCK OperatorHoldHandler IMPLEMENTS IWasherQualityHandler",
            "FUNCTION_BLOCK RejectBatchHandler IMPLEMENTS IWasherQualityHandler",
            "Release.SetNext(NextHandler := AutoDose)",
            "AutoDose.SetNext(NextHandler := ExtendRinse)",
            "ExtendRinse.SetNext(NextHandler := OperatorHold)",
            "OperatorHold.SetNext(NextHandler := RejectBatch)",
            "Chain : IWasherQualityHandler",
        ],
    ),
    (
        "battery_energy_storage_facade",
        &[
            "FUNCTION_BLOCK EnergyStorageCabinet",
            "METHOD PUBLIC Enable",
            "METHOD PUBLIC Disable",
            "METHOD PUBLIC Snapshot : BessSnapshot",
            "INTERFACE IBessAlarmSubscriber",
            "FUNCTION_BLOCK BessHistorianSubscriber IMPLEMENTS IBessAlarmSubscriber",
            "FUNCTION_BLOCK BessMqttSubscriber IMPLEMENTS IBessAlarmSubscriber",
            "FUNCTION_BLOCK BessAlarmBus",
            "AlarmBus.Subscribe",
            "AlarmBus.Publish",
        ],
    ),
    (
        "warehouse_conveyor_merge_mediator",
        &[
            "INTERFACE IInfeedConveyor",
            "FUNCTION_BLOCK InfeedConveyor IMPLEMENTS IInfeedConveyor",
            "FUNCTION_BLOCK MergeMediator",
            "METHOD PRIVATE TryGrant",
            "Lane : IInfeedConveyor",
            "Lanes : ARRAY[1..3] OF IInfeedConveyor",
            "TryGrant(Lane := Lanes[",
        ],
    ),
    (
        "cleanroom_pressure_strategy_composite",
        &[
            "INTERFACE IRoomNode",
            "FUNCTION_BLOCK RoomNode IMPLEMENTS IRoomNode",
            "FUNCTION_BLOCK RoomSuite IMPLEMENTS IRoomNode",
            "METHOD GetChild : IRoomNode",
            "INTERFACE IPressureStrategy",
            "FUNCTION_BLOCK NormalPressureStrategy IMPLEMENTS IPressureStrategy",
            "FUNCTION_BLOCK CleaningPressureStrategy IMPLEMENTS IPressureStrategy",
            "FUNCTION_BLOCK EmergencyPressureStrategy IMPLEMENTS IPressureStrategy",
            "ActiveStrategy : IPressureStrategy",
            "ActiveStrategy.TargetPressure",
        ],
    ),
    (
        "cooling_tower_facade_template",
        &[
            "FUNCTION_BLOCK CoolingTowerCell",
            "FUNCTION_BLOCK BaseTowerSeasonTemplate",
            "METHOD PUBLIC RunTemplate : TowerResult",
            "METHOD PUBLIC FanThreshold : REAL",
            "METHOD PUBLIC FreezeThreshold : REAL",
            "FUNCTION_BLOCK SummerTowerTemplate EXTENDS BaseTowerSeasonTemplate",
            "FUNCTION_BLOCK WinterTowerTemplate EXTENDS BaseTowerSeasonTemplate",
            "Summer.RunTemplate",
            "Winter.RunTemplate",
        ],
    ),
    (
        "kiln_dryer_decorator_strategy",
        &[
            "INTERFACE IMoistureSource",
            "FUNCTION_BLOCK RawMoistureInput IMPLEMENTS IMoistureSource",
            "FUNCTION_BLOCK MoistureClampDecorator IMPLEMENTS IMoistureSource",
            "FUNCTION_BLOCK MoistureFilterDecorator IMPLEMENTS IMoistureSource",
            "Moisture : IMoistureSource",
            "INTERFACE IDryingStrategy",
            "FUNCTION_BLOCK SoftwoodStrategy IMPLEMENTS IDryingStrategy",
            "FUNCTION_BLOCK HardwoodStrategy IMPLEMENTS IDryingStrategy",
            "ActiveStrategy : IDryingStrategy",
        ],
    ),
    (
        "airport_baggage_command_observer",
        &[
            "INTERFACE IBaggageCommand",
            "FUNCTION_BLOCK DivertLeftCommand IMPLEMENTS IBaggageCommand",
            "FUNCTION_BLOCK DivertRightCommand IMPLEMENTS IBaggageCommand",
            "FUNCTION_BLOCK RejectBagCommand IMPLEMENTS IBaggageCommand",
            "INTERFACE IBaggageEventSubscriber",
            "FUNCTION_BLOCK BaggageHistorianSubscriber IMPLEMENTS IBaggageEventSubscriber",
            "FUNCTION_BLOCK BaggageMqttSubscriber IMPLEMENTS IBaggageEventSubscriber",
            "FUNCTION_BLOCK BaggageEventBus",
            "CurrentCommand : IBaggageCommand",
            "METHOD PUBLIC SelectCommand : IBaggageCommand",
            "Bus.Publish",
        ],
    ),
    (
        "dairy_separator_adapter_state",
        &[
            "INTERFACE ISeparatorDrive",
            "FUNCTION_BLOCK AbbSeparatorDriveAdapter IMPLEMENTS ISeparatorDrive",
            "FUNCTION_BLOCK SiemensSeparatorDriveAdapter IMPLEMENTS ISeparatorDrive",
            "Drive : ISeparatorDrive",
            "INTERFACE ISeparatorState",
            "FUNCTION_BLOCK IdleState IMPLEMENTS ISeparatorState",
            "FUNCTION_BLOCK SpinUpState IMPLEMENTS ISeparatorState",
            "FUNCTION_BLOCK ProductionState IMPLEMENTS ISeparatorState",
            "FUNCTION_BLOCK DischargeState IMPLEMENTS ISeparatorState",
            "FUNCTION_BLOCK CipState IMPLEMENTS ISeparatorState",
            "FUNCTION_BLOCK FaultState IMPLEMENTS ISeparatorState",
            "Current : ISeparatorState",
            "METHOD PUBLIC ResolveState : ISeparatorState",
            "Drive.Decode",
        ],
    ),
    (
        "district_pump_network_proxy_mediator",
        &[
            "INTERFACE IStationProxy",
            "FUNCTION_BLOCK LocalStationProxy IMPLEMENTS IStationProxy",
            "FUNCTION_BLOCK RemoteStationProxy IMPLEMENTS IStationProxy",
            "FUNCTION_BLOCK DemandMediator",
            "METHOD PRIVATE AcceptProxy",
            "Station : IStationProxy",
            "AcceptProxy(Station := NorthRemote",
            "AcceptProxy(Station := EastRemote",
            "RemoteStaleCountValue",
        ],
    ),
    (
        "closed_loop_polymorphism",
        &[
            "Loop : IClosedLoopController",
            "PiLoop : PiController",
            "PidLoop : PidController",
        ],
    ),
    (
        "temperature_zone_composition",
        &[
            "FUNCTION_BLOCK TemperatureZoneController",
            "Filter : Pt1Filter",
            "Controller : PidController",
            "Cabinet : ZoneModel",
            "ZoneA : TemperatureZoneController",
            "ZoneB : TemperatureZoneController",
        ],
    ),
];

/// The bound outputs of the OSCAT examples that drive no actuator, so need no safe state, by
/// project and tag, each with the reason: alarm, fault and lamp indications, a horn, a relay to the
/// fire panel, an alarm code, an indication of a refused dose, and a measured value passed on to a
/// control system (checklist G351).
const OUTPUTS_WITHOUT_A_SAFE_STATE: &[(&str, &str)] = &[
    ("boiler_room_heating_plant/oop", "BoilerRoom.AlarmOut"),
    ("chemical_dosing_command/oop", "Dosing.RejectOut"),
    ("cip_wash_state/oop", "Cip.AlarmOut"),
    ("cleanroom_pressure_strategy_composite/oop", "Cascade.AlarmOut"),
    ("cold_storage_plant/oop", "Plant.AlarmOut"),
    ("crane_hoist_adapter_state/oop", "Crane.AlarmOut"),
    ("district_pump_network_proxy_mediator/oop", "Network.StaleAlarmOut"),
    ("hvac_air_handling_unit/non-oop", "Ahu.FireAlarmRelay"),
    ("hvac_air_handling_unit/oop", "Ahu.FireAlarmRelay"),
    ("multi_product_batch_reactor/non-oop", "Reactor.AlarmOut"),
    ("multi_product_batch_reactor/oop", "Reactor.AlarmOut"),
    ("pasteurizer_quality_chain/oop", "Pasteurizer.AlarmOut"),
    ("pharma_filling_builder_state/oop", "Filler.FaultOut"),
    ("refinery_temperature_conditioning/oop", "Conditioning.ConditionedRaw"),
    ("tank_farm_transfer_skid/oop", "Farm.AlarmLampOut"),
    ("tank_farm_transfer_skid/oop", "Farm.AlarmHornOut"),
    ("water_booster_pump_station/oop", "Station.AlarmOut"),
    ("water_booster_pump_station/oop", "Station.AlarmCodeOut"),
];

/// Checklist G351: every bound output of an OSCAT project with an `io.toml` that drives an
/// actuator, a pump, a fan, a valve, a damper, a heater, a drive's speed, a diverter or a gate,
/// has an `[[io.safe_state]]` entry, which the runtime writes when it stops or faults
/// (specification 11, I/O drivers); the outputs that drive none are listed above. Catches an
/// actuator's output left out of the safe state, as 23 outputs of 13 projects were before this
/// check, and an exemption that names an output its project no longer binds.
#[test]
fn every_oscat_output_that_drives_an_actuator_has_a_safe_state() {
    let mut missing = Vec::new();
    let mut exemptions_seen = Vec::new();
    for example in oscat_example_dirs() {
        let slug = example
            .file_name()
            .expect("example folder name")
            .to_string_lossy()
            .to_string();
        for project in ["non-oop", "oop"] {
            let dir = example.join(project);
            let Ok(io_text) = std::fs::read_to_string(dir.join("io.toml")) else {
                continue;
            };
            let io: toml::Value = toml::from_str(&io_text).expect("io.toml parses");
            let safe: Vec<String> = io
                .get("io")
                .and_then(|io| io.get("safe_state"))
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|entry| entry.get("address").and_then(toml::Value::as_str))
                .map(str::to_string)
                .collect();
            let configuration = std::fs::read_to_string(dir.join("src").join("Configuration.st"))
                .expect("read Configuration.st");
            let key = format!("{slug}/{project}");
            for line in configuration.lines() {
                let Some((tag, rest)) = line.trim().split_once(" AT ") else {
                    continue;
                };
                let address = rest.split_whitespace().next().unwrap_or("");
                if !address.starts_with("%Q") {
                    continue;
                }
                if OUTPUTS_WITHOUT_A_SAFE_STATE.contains(&(key.as_str(), tag)) {
                    exemptions_seen.push((key.clone(), tag.to_string()));
                } else if !safe.iter().any(|entry| entry == address) {
                    missing.push(format!("{key}: {tag} at {address}"));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "outputs that drive an actuator without a safe state:\n{}",
        missing.join("\n")
    );
    for (key, tag) in OUTPUTS_WITHOUT_A_SAFE_STATE {
        assert!(
            exemptions_seen
                .iter()
                .any(|(seen_key, seen_tag)| seen_key == key && seen_tag == tag),
            "{key}: the exempted output {tag} is not bound any more"
        );
    }
}

/// The OSCAT folder README is the index of the pairs (specification 25 §3.5): its table links each
/// example folder's README once, and no other. Catches an example added without its row, a row
/// left for a folder that is gone, and a row that names a folder twice.
#[test]
fn the_oscat_index_links_every_example_once() {
    let index =
        std::fs::read_to_string(oscat_examples_root().join("README.md")).expect("the OSCAT index");
    let mut linked: Vec<String> = index
        .lines()
        .filter(|line| line.starts_with("| ["))
        .filter_map(|line| line.split("](./").nth(1))
        .filter_map(|rest| rest.split("/README.md)").next())
        .map(str::to_string)
        .collect();
    linked.sort();
    let mut folders: Vec<String> = oscat_example_dirs()
        .iter()
        .map(|dir| {
            dir.file_name()
                .expect("an example folder")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    folders.sort();
    assert_eq!(linked, folders);
}
